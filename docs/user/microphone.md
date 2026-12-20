# Singing through the app

Plug a microphone into your computer's audio input (or a USB audio
interface) and choose it in **Settings › Audio › Microphone**. The input
must record at the app's sample rate (the audio device's rate); if it
cannot, a message says so.

The **MIC** button at the top right switches your voice on and off. It is
**off every time the app starts**, so a microphone left near a speaker
never howls on its own. For the same reason it switches off whenever
you choose another microphone or the microphone is unplugged, and it
does nothing while no microphone is open. The small bar along its bottom shows the input level
even while the voice is off: sing and check it moves before switching on.

Your voice comes out in the middle of the mix with the keyboard and the
style, goes through the master equaliser and limiter, and is part of
every [recording](recording.md).

## The voice chain

In **Settings › Audio**, once a microphone is chosen:

- **Microphone channel**: the input's first channel, or both channels
  mixed (for an interface with the microphone on either side).
- **Voice gain**: −24 to +24 dB.
- **Low cut**: takes out rumble and handling noise below its corner
  (40–300 Hz).
- **Voice compressor**: evens out loud and soft singing: the threshold
  (−60–0 dB), the ratio (1–20) and makeup gain (0–24 dB).
- **Voice echo**: repeats after the echo time (20–2000 ms), with
  feedback (how long the repeats last) and level.
- **Voice reverb** and **Voice chorus**: how much of the voice goes to
  the app's reverb and chorus (0–127).

There is no vocal harmony.

**Microphone on/off** can be bound to a MIDI control or a computer key in
**Settings › Controls**, for a foot switch.

## Latency

The app keeps a little of the input in hand so a late input never stops
the sound: about half of `mic.queue_ms` (default 40 ms, so about 20 ms),
plus your audio device's own delay. If the input does arrive late, that
moment is silent. A smaller `mic.queue_ms` in `config.json` lowers the
delay, at the risk of more gaps.
