# Troubleshooting

What goes wrong is said in **Notices**, in the status line, and the music goes on with
what works.

## No sound

1. In **Settings › Audio**, look at **Status**. If it is not playing, choose the device
   and press **Apply and restart audio**.
2. If the status names a sample rate, the device only works at that one: choose it under
   **Sample rate** and restart the app.
3. If the device works, look at the volume of the part and the main one, and at whether a
   sound library is loaded (**Settings › Sound**).

When a device is unplugged, the style keeps its place in silence and the app opens the
device again when it comes back.

## Clicks or gaps

**Xruns**, in the status line and in **Settings › Audio**, counts the dropouts.

- Raise the **Buffer size** and restart the app. Keys answer a little later.
- Close other programs.
- If **Real-time priority** says that the system did not give it, the sound competes with
  the other programs. On Linux your user needs permission for real time.
- Lower the maximum number of voices.

## The keyboard does nothing

In **Settings › MIDI**, see that its port is there and ticked. One that is not plugged in
says "(not connected)" and opens by itself when it comes back. Another program may be using
it: on Windows, many drivers let only one open it.

The shortcuts of the computer keyboard do nothing in some windows: see
[Keyboard](keyboard.md).

## A note that does not stop

Escape silences everything.

## A file does not load

The notice names the file and the reason: it is not of a known format, it cannot be read,
or the memory for samples is full, and then some sounds are missing.

## A plugin stops

The part plays its sampler sound instead, and the notice names the plugin. Plugins run
apart from the app, so one that fails does not take the music with it. If none starts, see
that `fauste-keys-plugin-host` is next to the app; every package has both.

## "The interface hit an error"

The music keeps playing. Press **Restart interface**.

## Telling the author

Open an [issue](https://github.com/sanchezfauste/fauste-keys/issues) with what you did, what
happened, and the files of the `logs` folder
([where](data-and-backups.md#where-the-app-keeps-its-files)). They may have file paths and
names of devices: look at them before you send them. Nothing is ever sent by itself.
