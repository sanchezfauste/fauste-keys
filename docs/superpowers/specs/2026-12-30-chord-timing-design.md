# Chord changes in time — design

Status: approved by the maintainer on 2026-12-30. Rules R81–R83 of the
[main spec](2026-12-08-fauste-keys-design.md).

## Why

A chord struck right on the beat must sound with the beat. Measured with a
bass note on the beat and three fingers landing over 16 ms, in the default
`SingleFinger` mode the old chord's bass sounded for 65 ms and then bent to
the new one: the reading waited 50 ms after the last key even when the chord
was complete. With a part whose table says *stop*, the bass note was lost.

## Approaches

- **A. Read a complete chord at once.** Simple; leaves the one- and two-key
  chords and the late hand as they were.
- **B. A, hold the notes due while a chord is read, and correct the ones
  just attacked.** Chosen.
- **C. Snap chord changes to the beat.** Rejected: it would move chords
  played off the beat or anticipated on purpose.

## Rules

**R81 A full triad is read at once.** In `SingleFinger`, when a key goes
down and the held keys, all struck together, form a full triad (R8), the
chord is read there and then; moving from chord to chord finger by finger
still waits. A key that follows within the window makes a larger chord,
read as before. Fewer note names, and more, still wait for the chord window;
a doubled note does not count as another.

**R82 Notes due wait for the chord.** While the window is open and the keys
held so far do not already say the chord that sounds, notes of the
transposed parts that are due are held back. They attack when the chord is
read, on the new chord, and no later than two chord windows after their
time (each key that lands restarts the window). A note that would have
ended meanwhile, or right after its late attack, keeps its length. The rhythm
parts never wait. In `FullKeyboard` this begins at the third new note name,
so melody notes hold nothing back.

**R83 A note just attacked is corrected.** When the hand changes the chord,
a transposed note whose attack came at most `arranger.late_chord_ms`
(default 80, 0..=500; 0 turns it off) before the first key of the chord went
down attacks again at the new chord's pitch, whatever its retrigger rule
says. The same pitch goes on sounding; with no pitch in the new chord it
stops. Older notes follow R31. `Fingered`, which
reads at every key, counts from the key that changed the chord, and
with fewer than three note names held moves the notes without a new attack.
A note attacks again once at most for a late chord; later changes move it.

**Recording (R76).** A chord is recorded where its first key was struck, not
where it was read.

The chord loop (R77) and transposing are not the hand's: they follow R31.

## The screen

Settings › Arranger gains *Late chord (ms)* beside the chord window.

## Limits

Held notes live in storage allocated beforehand; past it a note plays on
time. A stop, a section change or a restart drops the notes still held.
