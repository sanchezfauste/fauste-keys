# Getting started

Fauste Keys turns a computer and a MIDI keyboard into an arranger: the
left hand plays chords, a style plays the accompaniment, and the right
hand plays sounds from SF2, SF3 and SFZ libraries.

## Install

Download a package for your system from the project's
[Releases](https://github.com/sanchezfauste/fauste-keys/releases) page.
Packages come with every release after 0.2.0; until then, or for another
system, [build it](#build-from-source). Every file has a `.sha256` next to
it: to check a download, run `sha256sum -c <file>.sha256` on Linux, or
`shasum -a 256 -c <file>.sha256` on macOS.

### Linux

| Package | Install | Update | Remove |
|---|---|---|---|
| `.deb` (Debian, Ubuntu) | `sudo apt install ./fauste-keys_<version>_amd64.deb` | install the newer `.deb` the same way | `sudo apt remove fauste-keys` |
| `.rpm` (Fedora, openSUSE) | `sudo dnf install ./fauste-keys-<version>-1.x86_64.rpm` | install the newer `.rpm` | `sudo dnf remove fauste-keys` |
| AppImage (any distribution) | `chmod +x fauste-keys-<version>-x86_64.AppImage`, then run it | replace the file | delete the file |
| Flatpak bundle | `flatpak install --user fauste-keys-<version>-x86_64.flatpak` | install the newer bundle | `flatpak uninstall com.sanchezfauste.FausteKeys` |
| Archive | extract it and run `fauste-keys` | extract the newer one | delete the folder |

- **ARM64:** the `.deb`, the `.rpm`, the AppImage and the archive also come
  for ARM64 (`arm64` or `aarch64` in the name).
- **AppImage:** if it does not start because FUSE is missing, run it with
  `--appimage-extract-and-run`.
- **Flatpak:** the bundle needs the freedesktop runtime from Flathub (`flatpak
  remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`).
  It reads the files in your home folder, but not the plugins and
  SoundFonts installed with the system: use another package for those.

### Windows

Run `fauste-keys-<version>-x86_64-pc-windows-msvc.msi`. It installs for all
users under *Program Files* and adds a Start menu entry. A newer installer
replaces the installed version; **Settings → Apps** removes it. If the
release is not signed, SmartScreen warns about an unknown publisher: choose
**More info → Run anyway**. The `.zip` is a portable alternative: extract it
all and run `fauste-keys.exe`.

### macOS

Open `fauste-keys-<version>-macos-universal.dmg` and drag **Fauste Keys** to
**Applications**. The same app runs on Apple silicon and Intel (macOS 11 or
later). Update it the same way; to remove it, move it to the Bin. If the
release is not signed and notarised, macOS refuses the first start:

- macOS 15 and later: open **System Settings → Privacy & Security**, scroll
  to the message about Fauste Keys and choose **Open Anyway**.
- macOS 14 and earlier: right-click the app, choose **Open**, then confirm.

macOS asks for permission when you first choose a microphone in
**Settings › Audio**.

### Build from source

With a Rust toolchain (1.98 or newer):

```sh
cargo build --release --workspace
cargo run --release -p fk-app
```

The first command also builds `fauste-keys-plugin-host`, the helper that
runs CLAP and VST3 plugins, next to the app (keep the two together; every
package has both); without it, plugin instruments do not
start (everything else works).

On Linux the build needs the ALSA development package (`libasound2-dev`
on Debian and Ubuntu, `alsa-lib-devel` on Fedora).

`fauste-keys --help` lists the options; `--version` prints the version.

## The first start

Nothing plays when the app starts, or after a restart or a crash. The
first start has no style. On Linux it adds a General MIDI SoundFont
installed with the system, if there is one (in `/usr/share/sounds/sf2`
or `/usr/share/soundfonts`); otherwise, and on Windows and macOS, it has
no sound library either:

1. **Connect the keyboard.** Every MIDI input port is opened, and
   plugging a keyboard in later works too: the ports are scanned every
   two seconds. The **MIDI** dot at the top right of the display turns green when a port
   is connected; the **Audio** dot turns green when the audio device is
   playing, and red when it was lost (the app retries on its own).
2. **Add a sound library** (if none was found). Click the **Right 1** tile on
   the display (its sound shows "none") and then **Add sound libraries…** (later ones are added in
   [Settings › Sound](settings.md#sound)), and choose one or more
   `.sf2`, `.sf3` or `.sfz` files. A General MIDI SoundFont is the best
   start: styles ask for General MIDI sounds, and the sound map finds the
   closest sound for anything else ([where to find one](sounds.md)).
   Libraries load in the background;
   the status bar says when a file could not be loaded, and why.
3. **Choose a sound** for each part in the same window: sounds are
   grouped by family (Piano, Organ, Strings…), drum kits apart, and the
   search field filters them.
4. **Open a style** with the **Style** button (or the **L** key), which
   opens the [library](library.md) on styles (the **Song** button or **M**
   opens it on [MIDI songs](songs.md)): add the folders that hold your
   styles and songs once, then search and load. **Open file…** there opens a single
   style file (`.sty`, `.prs`, `.sst`, `.bcs`, `.pst`, `.pcs`). The
   sections the style has light up.

## Playing

![The main screen: the style wing at the left with Main B lit, the display in the centre with the Pop Ballad style, registration 2 recalled, a C major seventh, the bar and beat, the tempo, the sections and the three keyboard parts, the performance wing at the right with the Friday gig bank, the pads and the setlist, the transport block and the fader bank under them (the bass pulled down), and the on-screen keyboard with the split point](../images/main-screen.png)

- The main screen is laid out like an arranger's panel. The **style
  wing** at the left holds the style and song keys and the section keys;
  the **performance wing** at the right holds recording, the microphone,
  the registrations, the pads and the setlist; the **display** sits
  between them. Under them are the **transport block** (the switches,
  START/STOP, tempo and transpose) and the **fader bank**; the on-screen
  keyboard runs along the bottom. The panel grows with the window.
- The **display** gathers the keyboard's state. Its top line shows the
  style and its meter, the [registration](registrations.md) last
  recalled, and the MIDI and Audio dots. On its left are the chord you
  play in large letters, the bar and beat with one light per beat (the
  first in orange), the tempo, the transpose, and the section playing
  and the one waiting (with a cell for each section the style has). On
  its right a tile for each keyboard part shows its sound (see below).
  Its bottom line shows the [setlist](setlists.md) entry and the
  registration bank. The fields never move when their values change.
  While a MIDI song is in front it shows the song's name, bar, beat and
  tempo, and its lyrics in place of the sections.
- Only keys that show a state have a light: a section, a switch, a pad,
  a registration. Keys that act once (the presets, the arrows, the
  steps) have none.
- The **left** of the split point plays chords for the accompaniment
  (and the **Left** sound when it is on); the **right** plays **Right 1**,
  and **Right 2** when it is on. Drag the marker under the on-screen
  keyboard to move the split point. The keys you hold sink on the
  on-screen keyboard, as on a piano, and light up in orange: a key you
  strike hard goes down at once, a soft one more slowly, and pressing
  harder on a held key (aftertouch, on keyboards that send it) pushes it
  a little further into the felt.
- The **pitch wheel** at the left of the on-screen keyboard bends the
  pitch of what you play: roll it up or down with the mouse, and it
  springs back to the centre when you let go. It also follows your MIDI
  keyboard's own wheel.
- **START/STOP** starts or stops the style; while it plays, the button
  flashes on every beat, in orange on the first beat of the bar. With
  **SYNC START** on, the style waits for the first chord you play and
  the button blinks with the tempo; pressing **SYNC START** while the
  style plays stops it and waits for your next chord. With **SYNC STOP**
  on, the style stops when the left hand lets go.
- **INTRO 1–3**, **MAIN A–D**, **BREAK** and **ENDING 1–3** choose
  sections. The playing section is lit, the next one blinks with the
  beat; a section the style does not have is greyed out. While the
  style is stopped, the main it will start on is lit dimly.
- Pressing a **MAIN** while the style plays switches to it at the end
  of the bar, with no fill. **FILL A–D** play a fill and then go to that
  main: **FILL B** while Main A plays fills into Main B; the fill of the
  main playing repeats it. With **AUTO FILL** on, pressing a MAIN plays
  the fill on its own, as before (it is off at first; also in
  [Settings › Arranger](settings.md#arranger)).
- **HARMONY** adds chord notes under each Right 1 note, or an echo;
  the type is chosen in [Settings › Arranger](settings.md#arranger) and
  kept in registrations.
- **PAD 1–4** play short MIDI phrases over the music: each pad plays
  its phrase once (or over and over, when set to loop), moved to the
  chord you hold. While the style runs a pad starts on the next beat;
  pressing it again stops it at the end of the bar, and the stop button
  stops them all. Give each pad a MIDI file in
  [Settings › Arranger](settings.md#arranger); write the phrase in C
  major and it follows any chord.
- **PRESET 1–4** set up the keyboard parts as the style suggests: each
  part's sound and volume, with the accompaniment on. Which parts play
  is left as you set it. Only the
  presets the loaded style has are enabled, and nothing changes until
  you press one. They can also be bound to a pedal or key in
  [Settings › Controls](settings.md#controls).
- **ACMP** turns chord following on and off. Under each of the **style
  parts** (rhythm, bass, chords, pad, phrases), **M** mutes it (its
  light turns red) and **S** solos it (blue): while any part is soloed,
  only the soloed parts play, and switching the last solo off brings the
  others back. Loading another style keeps the solos; recalling a
  [registration](registrations.md) sets its own mutes and clears them.
- Each style part's **fader** shows the part's volume as
  the style sets it, and follows the style when a section changes it.
  Move it and your volume takes over for that part: the style's own
  volume changes no longer reach it, and a line across the fader's cap
  lights up. Each style remembers its faders, even after a restart, and
  a [registration](registrations.md) stores them too. Double-click a
  fader to give that part back to the style; **Reset** gives every part
  back. Muting a part and moving its fader are separate: a muted part
  stays muted whatever its fader.
- **TEMPO** `−`/`+` change it by one BPM; **TAP** sets it from your
  taps. **TRANSPOSE** `−`/`+` move everything by a semitone. The display
  shows both.
- Every fader in the bank has the same width, with a small display
  under it that shows its name and value. **KBD**, **STYLE** and
  **MAIN**, at the right of the bank, are the volumes of the keyboard
  parts, the style and the whole output, in dB. The **Reset** over the
  keyboard parts puts Right 1, Right 2 and Left back to their default
  volume. A fader also
  moves from the computer keyboard: select it with Tab, then the arrow
  keys move it by one step, Page Up and Page Down by an eighth.
- **FX** on a keyboard part opens its insert effect: a **rotary
  speaker**, an **amp**, a **delay**, a **distortion** or a **phaser**,
  with its own controls and a **mix**. The button is lit when the part
  has an effect. The rotary speaker turns fast while the modulation
  wheel is past halfway, or with **Fast** in the panel or the `R` key.
- **Right 1**, **Right 2** and **Left** each have a tile on the
  display: the sound with its family's icon and colour, and where it
  stands in its family (*Piano · 2 / 8*). **◀** and **▶** at its top
  right step to the previous and next sound, across families, so you
  can try trumpets one after another while you play. **OCT** `−`/`+`
  move the part by an octave, **FX** and **ARP** open its effect and its
  arpeggiator. A part that is off is dimmed. In the fader bank each part
  has its fader, and **ON**/**OFF** under Right 2 and Left switches them.
- A keyboard part's **tile** opens the sound picker. Besides the
  sounds of your libraries it lists, under **Plugins**, the CLAP
  and VST3 instruments found in Settings › Sound. A plugin starts in its own
  process (the display says *starting* until it plays); if it crashes, or
  is too slow for the audio, the part goes back to its library sound and
  a notice says so. Choosing a library sound for the part plays it
  instead of the plugin. A part playing a plugin has no FX: the plugin
  brings its own effects, and **View** in that place opens the plugin's
  own window (see [Plugin instruments](sounds.md#plugin-instruments)).
- The sound picker also offers the **Drawbar organ**, which needs no
  sound library. A part playing it shows *Drawbar organ* on its sound
  display, which then opens the organ: nine **drawbars** from 16′ to 1′
  (0–8 each), **Percussion** (2nd or 3rd harmonic, fast or slow, soft),
  struck only on the first note of a legato phrase, **Key click**, and
  **Vibrato and chorus** at three depths. **Choose another sound…**
  goes back to the picker. Pair it with the rotary speaker under FX.
  MIDI controllers can move the drawbars (Settings › Controls, *Organ
  drawbar*).
- **ARP** on Right 1 and Right 2 opens the part's **arpeggiator**: when
  on, the keys you hold on that part play one after another (up, down,
  up-down, down-up, as played, random, or the whole chord) at the chosen
  **rate**, from 1/4 to 1/32 with triplets, following the style's tempo,
  or the song's while one plays. **Octaves** spreads it over 1–4
  octaves, **Gate** sets how long each note lasts, **Swing** delays every
  second step, and **Latch** keeps it playing after you let go until you
  press new keys. Velocity is as you played or fixed. Right 1 plays no
  harmony while its arpeggiator is on. Switching the part off stops it.
  The button is lit when it is on.
  Registrations keep the organ and the arpeggiator; both are off when
  the app starts.
- **PANIC** silences everything at once (and stops a latched
  arpeggiator).

![The sound picker for Right 2: a search field, the Drawbar organ, and the sounds of the libraries grouped by family](../images/guide/sound-picker.png)

![The Right 1 organ: nine drawbars from 16′ to 1′, Percussion, Key click and Vibrato and chorus](../images/guide/organ.png)

![The Right 1 arpeggiator: the switch, Latch, the pattern, the rate, Octaves, Gate, Swing and Velocity](../images/guide/arpeggiator.png)

## Playing without a MIDI keyboard

- **With the mouse**: press a key of the on-screen keyboard to play it,
  and drag across the keys to glide. The lower on the key you press, the
  louder it sounds. The keys play as a MIDI keyboard's would: the left
  of the split point plays chords for the accompaniment.
- **With the computer keyboard**: switch on **Computer keyboard** in the
  status bar at the bottom. The home row plays the white keys from middle
  C (A S D F G H J K L ; '), the row above the black keys (W E T Y U O P);
  **Z** and **X** move an octave down and up, and the octave is shown
  beside the switch. While it is on, the shortcuts on those letters
  (S, J, K, L) rest; the function keys, arrows, Space and the digits
  keep working. The app remembers the switch.
- Notes held when the window loses the focus, or when stage mode or the
  settings hide the keyboard, are let go.

The status bar shows the voices playing, the processing load, the
latency and the audio dropouts (xruns), the sounds the sound map had to
substitute, and the files that did not load.

## Pedals

The sustain pedal (controller 64) works as on any keyboard. The soft
pedal steps to the next variation and the sostenuto pedal starts and
stops the style; [Settings › Controls](settings.md#controls) changes
these and binds any other pedal, key or controller.

## Computer-keyboard shortcuts

| Key | Action |
|---|---|
| Space | Start/Stop (of the song when it is in front, see [MIDI songs](songs.md)) |
| F1–F4 | Main A–D |
| F5 | Fill |
| F6 | Break |
| F7 | Intro 1 |
| F8 | Ending 1 |
| F9 | Tap tempo |
| ↑ / ↓ | Tempo up / down (the song's tempo ratio when it is in front) |
| → / ← | Transpose up / down |
| Escape | Panic |
| L | Open the library on styles |
| M | Open the library on songs |
| Home | Stop the MIDI song |
| J / K | Previous / next bar of the MIDI song |
| 1–8 | Registration 1–8 of the selected bank |
| Page Up / Page Down | Previous / next registration bank |
| S | Store mode (the next slot stores) |
| . / , | Next / previous setlist song |
| F11 | Stage mode on or off |
| R | Rotary speaker slow / fast |

Shortcuts do nothing while you type in a text field, while the About
window, the library or the registration name window is open (Escape closes it), while the Setlists window is open (close it with its ✕), or in the settings (Escape goes back). Change them in
[Settings › Controls](settings.md#controls).

## Where the app keeps its files

| System | Folder |
|---|---|
| Linux | `~/.local/share/fauste-keys` |
| Linux, Flatpak | `~/.var/app/com.sanchezfauste.FausteKeys/data/fauste-keys` |
| Windows | `%APPDATA%\fauste-keys\data` |
| macOS | `~/Library/Application Support/fauste-keys` |

The folder holds `config.json` (every setting), `soundmap.json` (the
sound substitutions), `favourites.json` (the favourite styles), `mixes.json` (each style's
and song's faders) and
`registrations/` (one file per registration bank) and `setlists/` (one
file per setlist), each with a few
backups, `library.sqlite` (the library's index, rebuilt
if deleted), `window.ron` (the window's size and place), `Recordings/`
(your [recordings](recording.md)) and `logs/`
(the log, and a crash report if the interface ever fails). Setting the
environment variable `FAUSTE_KEYS_HOME` to another folder starts the app
with a separate state there.

If the interface ever hits an error, the music keeps playing and a
banner offers **Restart interface**.

## About

The info button at the top right, next to the gear, opens the About
window: the version, the author and the project's link, the copyright,
the licence, a short disclaimer and the licences of the bundled fonts and
icons. **Close** or
Escape closes it.

![The About window: the version, the author with the project's link, the copyright, the licence, the disclaimer and the bundled components](../images/guide/about.png)
