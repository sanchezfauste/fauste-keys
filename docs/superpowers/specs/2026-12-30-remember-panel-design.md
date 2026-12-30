# Remember the panel: design

Approved by the maintainer on 2026-12-30 (issue #86).

## Intent

A keyboard comes back the way it was left. Today the application keeps the
settings, the sound libraries and each part's sound, but forgets the style,
the tempo and the rest of the panel, although R28 already says the style is
loaded (stopped) at start-up.

## Design

- **R74** At start-up the panel returns as it was last: the style with its
  tempo, Main variation and part mutes, the MIDI song when one was in front
  (with its tempo ratio, mutes and solos), accompaniment on or off,
  transpose, left-hand chords, each keyboard part's volume, octave, on/off,
  drawbar organ and arpeggiator, the keyboard and style group faders,
  the chord loop (switched off, R80) and the registration bank. Everything is stopped (R28); sync start and sync
  stop follow the configuration.
- The panel is kept in its own file, `panel.json`
  (`fk_model::panel::Panel`). It holds only what no other file keeps:
  sounds, plugins, insert effects, split point, chord mode, harmony, pads
  and effects stay in `config.json`, and the faders of each style and song
  in `mixes.json`, so two files never disagree after a crash.
- It is saved once the panel has rested for `tuning.mix_save_delay_ms`, and
  when quitting. It is not saved while a restored style or song is still
  loading or the audio device has not opened yet, while a style is previewed or while the style editor is open:
  the last panel before them stays.
- A style or song file that is gone gives the usual notice and the rest of
  the panel returns. The style's path is kept until another style is
  loaded, so a drive that was not connected is found the next time; a preview, a
  file that cannot be read or a style never saved does not replace it. A
  song that is gone is forgotten.
- `panel.restore_at_start` (default true; Settings › Arranger, *Remember
  the panel when the app closes*). Off: the application starts as before
  and the panel is not saved.
- `panel.json` is untrusted: a damaged file is set aside and a backup used;
  a field that cannot be read takes its default; values are clamped.

## Approaches

- **A file of its own (picked).** Small writes, own backups.
- Fields in `config.json`: every tempo change would rewrite the settings
  and rotate their backups away.
- A start-up registration chosen by the player: needs storing by hand, and
  the last state is still lost.

## Non-goals

The playing position, part and mixer solos of the style, the registration
last recalled, the setlist's current entry, the microphone switch.
