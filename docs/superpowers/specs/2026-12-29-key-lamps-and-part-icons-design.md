# Key lamps and part icons: design

Approved by the maintainer on 2026-12-29.

## Intent

A light on a key promises a state. Keys that only act must not have one,
and a part's tile must show the family of the sound that plays from the
first start on.

## Problems

1. The main spec (Keys) gives a light window only to keys that show a
   state, but 28 action keys are drawn with `widgets::button`, which always
   has one: Panic and the status bar's lists, the song's stop and bar
   steps, leaving the stage view, the setlist editor's move and remove
   keys, and the settings' action keys.
2. Until a sound is chosen, `config.sound.keyboard[part]` is `None` and the
   conductor plays the part's General MIDI default. The snapshot carries
   only that sound's name, so the tile falls back to the note icon, shows
   no place in the family, and ◀ ▶ start from an end of the list.

## Design

- Action keys use `widgets::action` / `icon_action`. Sections, fills,
  Break, pads, registrations, Rec, Mic, Store, Freeze, M/S, switches and
  tabs keep their window.
- `Snapshot` gains `keyboard_choices: [Option<SoundChoice>; 4]`: the preset
  each part really plays, chosen or default. The tile and the ◀ ▶ steps
  read it instead of the configuration. The note icon stays for a part
  with no sound.
- The screenshot scene sets it, so the guide's images show the icons.

## Approaches

- **Publish the resolved preset (picked).** One source of truth; also right
  when a chosen sound's source is gone and the default plays instead.
- Write the default into the configuration: turns a default into a choice
  and ties it to one source.
- Guess the family from the name: fragile.

## Non-goals

No change to the look of keys, to which sounds are the defaults, or to
what registrations store.
