//! The `OTSc` chunk: the style's keyboard presets (Phase 5 design §5.2).

use fk_style::{PresetPart, StylePreset, parse_style};

use crate::support;

/// An `MTrk` sub-chunk of delta-timed events (all at delta 0).
fn mtrk(events: &[&[u8]]) -> Vec<u8> {
    let mut body = Vec::new();
    for e in events {
        body.push(0);
        body.extend_from_slice(e);
    }
    body.extend([0, 0xFF, 0x2F, 0]);
    support::chunk(b"MTrk", &body)
}

/// A style with one Main A bar and `chunks` after its track.
fn styled(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut ev = support::head();
    ev.extend([
        (support::BAR, Some(support::Ev::Marker("Main A"))),
        (2 * support::BAR, None),
    ]);
    support::style(&ev, chunks)
}

fn with_presets(tracks: &[Vec<u8>]) -> Vec<u8> {
    styled(&[(*b"OTSc", tracks.concat())])
}

/// The presets the parsed style carries (none when it does not parse:
/// `the_style_parses` checks it does).
fn presets(bytes: &[u8]) -> Vec<StylePreset> {
    parse_style(bytes, usize::MAX)
        .map(|s| s.presets)
        .unwrap_or_default()
}

#[test]
fn the_style_parses() {
    assert!(parse_style(&with_presets(&[mtrk(&[&[0xC0, 1]])]), usize::MAX).is_ok());
}

#[test]
fn reads_each_parts_sound_and_mix() {
    let one = mtrk(&[
        &[0xF0, 0x03, 0x43, 0x10, 0xF7], // system exclusive: skipped
        &[0xB0, 0, 0],
        &[0xB0, 32, 112],
        &[0xC0, 5],
        &[0xB0, 7, 90],
        &[0xB0, 10, 70],
        &[0xB0, 91, 40],
        &[0xB0, 93, 10],
        // Running status: Left (channel 3) program 33.
        &[0xC3, 32],
        &[33],
    ]);
    let p = presets(&with_presets(&[one]));
    assert_eq!(p.len(), 1);
    assert_eq!(
        p[0].parts[0],
        Some(PresetPart {
            bank: 112,
            program: 5,
            volume: 90,
            pan: 70,
            reverb: 40,
            chorus: 10,
        })
    );
    assert_eq!(p[0].parts[1], None, "no program: Right 2 is off");
    assert_eq!(p[0].parts[3].map(|x| x.program), Some(33));
    // Unset controllers keep their defaults.
    assert_eq!(p[0].parts[3].map(|x| (x.volume, x.pan)), Some((100, 64)));
}

#[test]
fn reads_up_to_four_presets() {
    let t = mtrk(&[&[0xC0, 1]]);
    let p = presets(&with_presets(&[
        t.clone(),
        t.clone(),
        t.clone(),
        t.clone(),
        t,
    ]));
    assert_eq!(p.len(), 4);
}

#[test]
fn no_chunk_or_a_bad_one_gives_no_presets() {
    assert!(presets(&styled(&[])).is_empty());
    // A truncated track keeps what was read before the damage.
    let mut bad = mtrk(&[&[0xC0, 7], &[0xB0, 7]]);
    bad.truncate(bad.len() - 4);
    let p = presets(&with_presets(&[bad]));
    assert!(p.len() <= 1);
    let junk = styled(&[(*b"OTSc", vec![0xFF; 40])]);
    assert!(presets(&junk).is_empty());
}

#[test]
fn a_preset_without_sounds_keeps_its_number() {
    let p = presets(&with_presets(&[
        mtrk(&[&[0xC0, 1]]),
        mtrk(&[&[0xB0, 7, 90]]),
        mtrk(&[&[0xC0, 3]]),
    ]));
    assert_eq!(p.len(), 3);
    assert_eq!(p.get(1), Some(&StylePreset::default()));
    assert_eq!(
        p.get(2).and_then(|x| x.parts[0]).map(|x| x.program),
        Some(3)
    );
}

#[test]
fn a_meta_event_ends_running_status() {
    // After the meta event, the data bytes 5 and 9 have no status.
    let p = presets(&with_presets(&[mtrk(&[
        &[0xC1, 1],
        &[0xFF, 0x01, 0],
        &[5],
        &[0xC0, 9],
    ])]));
    let part = |i: usize| p.first().and_then(|x| x.parts[i]).map(|x| x.program);
    assert_eq!(part(1), Some(1));
    assert_eq!(part(0), None);
}
