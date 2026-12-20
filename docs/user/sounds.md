# Finding better sounds

Fauste Keys plays whatever sound libraries you give it. It ships none,
and it downloads nothing. This page explains what to look for and where
such libraries are usually published.

## Two kinds of library

- **A General MIDI SoundFont** (`.sf2` or `.sf3`). This is one file with
  the 128 General MIDI instruments and the drum kits, numbered the same
  way in every library of the kind. Styles ask for General MIDI sounds,
  so one such file gives **every style part** a sound. Start here.
  - Sizes range from a few MB to around 1 GB. A larger one usually has
    more velocity layers and longer samples, which matters most for
    piano, strings and brass.
- **SFZ instruments** (`.sfz` with a folder of WAV or FLAC samples).
  Each one is a single, deep instrument: a grand piano, an organ, a
  string section, a drum kit. Put one on **Right 1** and keep the
  SoundFont for the style.
  - An SFZ piano can take several GB. Fauste Keys reads large WAV
    samples from disk as they play, so it does not need that much memory
    (see [Settings › Sound](settings.md#sound)). FLAC samples and
    SoundFonts load into memory whole.

## What to look for

- **Velocity layers.** These are recordings at several playing
  strengths. More layers make soft and loud playing sound like
  different notes rather than the same note louder. Pianos benefit most
  (8 or more layers is good).
- **Release samples** (SFZ). These are the sound of a piano damper or
  an organ key letting go. Fauste Keys plays them when you release a key,
  and after the sustain pedal when it is down.
- **Round robins.** These are several takes of the same note, used in
  turn. A repeated drum hit or a fast run then does not sound like a
  machine gun.
- **Every key sampled** rather than one sample stretched over several
  keys. Stretched samples sound thinner the further they are played
  from their pitch.
- **Sample rate and size.** 44.1 or 48 kHz is enough. A higher rate
  costs memory and disk without a difference you will hear through the
  app.
- **Articulations** (for SFZ). Key switches, legato samples and
  pedal-down samples. Fauste Keys plays what the file describes.

## Licences

Read the licence before you rely on a library, especially for paid
work.

- **Permissive (public domain, or a licence that only asks for
  credit).** Use it for anything. Credit the author when the licence
  asks.
- **Share-alike.** You may use and share it. What you derive from the
  samples themselves (an edited library, for example) must be shared
  under the same terms. Playing music with it, live or recorded, is
  normally fine.
- **Non-commercial.** You may not use it for paid work: a paid gig, a
  commercial recording, a monetised video. It is fine at home.
- **"Free to use" with no licence text.** It is unclear what you may
  do. Ask the author, or keep it for practice.

A library that bundles samples from other sources may carry several
licences: read each one.

## Where libraries are published

Fauste Keys names no sites. These are the kinds of places where free
libraries usually live:

- **Sample-library authors' own pages.** Independent authors and small
  studios often give away a piano, an organ or a General MIDI set
  alongside their paid work.
- **Open-source music projects.** Notation programs, trackers and
  software synthesizers often bundle a General MIDI SoundFont under a
  free licence and publish it for download.
- **Community archives of SFZ and SoundFont instruments.** Sites
  collect free libraries with their licences, often sorted by
  instrument.
- **Musicians' forums.** Threads that compare free pianos or General
  MIDI sets are a good way to hear demos before downloading gigabytes.
- **Public-domain sample collections.** Academic and archive projects
  record instruments note by note and release them freely.

Download only from the author's or project's own page, or from an
archive that shows the licence. Prefer the SFZ or SF2 version when a
library comes in several formats.

## Adding a library

1. Unpack the download into a folder that stays where it is. An SFZ
   file finds its samples relative to itself.
2. Use **Add sound libraries…**, in the sound picker or in
   [Settings › Sound](settings.md#sound), and choose the `.sf2`, `.sf3`
   or `.sfz` file.
3. Choose it for a keyboard part in the sound picker.

For the style parts:

- A style part asking for a General MIDI sound plays it from the first
  library, **in the order they were added**, that has it. An SFZ
  instrument counts as program 1 (piano), so **add the General MIDI
  SoundFont first**. Otherwise an SFZ organ added before it would play
  every style part that asks for a piano.
- When a style asks for a sound no library has, the closest one plays.
  **Settings › Sound › Substituted style sounds** lists these
  substitutions, and **Choose sound…** fixes one for good. The choice
  is kept in the sound map.

## Plugin instruments

<a id="clap-instruments"></a>
A keyboard part can also play a **CLAP or VST3 instrument plugin**: a
synthesizer or sampler program in a `.clap` file or a `.vst3` bundle. Plugins are not built into Fauste
Keys and are not shipped with it; many free and open-source ones exist,
and their makers' pages say which systems they run on.

1. Install the plugin as its installer or page says. CLAP plugins go in
   the system's CLAP folder: `~/.clap` or `/usr/lib/clap` on Linux,
   `C:\Program Files\Common Files\CLAP` on Windows, and
   `~/Library/Audio/Plug-Ins/CLAP` on macOS; VST3 plugins in the VST3
   folder beside it (`~/.vst3` or `/usr/lib/vst3`,
   `C:\Program Files\Common Files\VST3`,
   `~/Library/Audio/Plug-Ins/VST3`). A plugin kept elsewhere is
   found once its folder is added in
   [Settings › Sound](settings.md#sound).
2. **Rescan plugins** in Settings › Sound.
3. In the sound picker of a keyboard part, choose it under **Plugins**.

Each plugin runs in a process of its own, so a plugin that crashes or
cannot keep up with the audio never stops the sound: its part goes back
to its library sound and a notice says so. Plugins play only on the
keyboard parts; the style parts and MIDI songs always play your sound
libraries. Registrations keep the plugin a part plays and its settings.

To change a plugin's sound, press **View** on its part's tile on
the display: the plugin's own window opens (on Linux it runs through X11,
which Wayland desktops provide). Change what you like and close the
window, with its close button or with **View** again: the part keeps the
change, also after a restart. Quitting Fauste Keys keeps it too. A plugin without a window of its own, or a
system without a display, gives a notice instead.

## A suggested set-up

- One good **General MIDI SoundFont** for the styles, added first: a
  mid-sized one (100–500 MB) is a fair balance.
- One **SFZ piano** for Right 1.
- Optionally, an **SFZ organ or strings** for Right 2 or Left, or the
  built-in **Drawbar organ**, which needs no library. Use an insert
  effect (**FX**: rotary speaker on an organ, for example) to finish the
  sound.
