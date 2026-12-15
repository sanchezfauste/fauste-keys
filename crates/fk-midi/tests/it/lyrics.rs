use fk_midi::testing::{SmfWriter, meta};
use fk_midi::{Lyrics, decode_text, parse_smf};

#[allow(clippy::unwrap_used)]
fn lyrics(bytes: &[u8]) -> Lyrics {
    Lyrics::from_smf(&parse_smf(bytes, 1 << 24).unwrap())
}

fn lyr(t: &[u8]) -> Vec<u8> {
    meta(0x05, t)
}

fn txt(t: &[u8]) -> Vec<u8> {
    meta(0x01, t)
}

fn note() -> Vec<u8> {
    vec![0x90, 60, 100]
}

/// A one-track file: a note at tick 0, then `events` as (delta, bytes).
fn file(events: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut all = vec![(0, note())];
    all.extend_from_slice(events);
    SmfWriter::new(0, 480).track(&all).build()
}

fn texts(l: &Lyrics) -> Vec<String> {
    l.lines.iter().map(|l| l.text()).collect()
}

#[test]
fn syllables_join_into_lines() {
    let l = lyrics(&file(&[
        (0, lyr(b"Hue")),
        (10, lyr(b"le a ")),
        (10, lyr(b"ai")),
        (10, lyr(b"re\r")),
        (10, lyr(b"ten")),
        (10, lyr(b"go")),
    ]));
    assert_eq!(texts(&l), vec!["Huele a aire", "tengo"]);
    let ticks: Vec<u64> = l.lines[1].syllables.iter().map(|s| s.tick).collect();
    assert_eq!(ticks, vec![40, 50]);
}

#[test]
fn line_breaks_in_every_position() {
    let l = lyrics(&file(&[
        (0, lyr(b"\rHa")),
        (10, lyr(b"ce")),
        (10, lyr(b"/Ten")),
        (10, lyr(b"go ")),
        (10, lyr(b"a\r\n")),
        (10, lyr(b"\r\n")),
        (10, lyr(b"b")),
    ]));
    assert_eq!(texts(&l), vec!["Hace", "Tengo a", "b"]);
    assert!(!l.lines[1].paragraph);
    assert!(l.lines[2].paragraph);
}

#[test]
fn backslash_starts_a_paragraph() {
    let l = lyrics(&file(&[
        (0, lyr(b"Uno\r")),
        (10, lyr(b"\\No ")),
        (10, lyr(b"s\xe9")),
    ]));
    assert_eq!(texts(&l), vec!["Uno", "No sé"]);
    assert!(l.lines[1].paragraph);
}

#[test]
fn underscore_shows_as_space() {
    let l = lyrics(&file(&[(0, lyr(b"no_es"))]));
    assert_eq!(texts(&l), vec!["no es"]);
}

#[test]
fn latin_text_and_utf8_both_decode() {
    assert_eq!(decode_text(b"vu\xe9l"), "vuél");
    assert_eq!(decode_text("conocí".as_bytes()), "conocí");
    assert_eq!(decode_text(b"\x80"), "€");
    assert_eq!(decode_text(b"\x81"), "");
    assert_eq!(decode_text(b"a\x00b\tc\r\n"), "abc\r\n");
}

#[test]
fn credits_headers_and_blank_tracks_are_not_sung() {
    let bytes = SmfWriter::new(1, 480)
        .track(&[
            (0, txt(b"@KHEADER")),
            (0, txt(b"@TSong")),
            (0, txt(b"@TArtist")),
            (0, txt(b"Sequenced by X\r")),
            (480, txt(b"Sung ")),
            (10, txt(b"words ")),
            (10, txt(b"of ")),
            (10, txt(b"the ")),
            (10, txt(b"whole ")),
            (10, txt(b"long ")),
            (10, txt(b"song")),
        ])
        .track(&[
            (0, txt(b"   ")),
            (0, txt(b"  ")),
            (0, txt(b" ")),
            (0, txt(b" ")),
        ])
        .track(&[(480, note())])
        .build();
    let l = lyrics(&bytes);
    assert_eq!(l.title.as_deref(), Some("Song"));
    assert_eq!(l.artist.as_deref(), Some("Artist"));
    assert_eq!(l.credits, vec!["Sequenced by X".to_string()]);
    assert_eq!(texts(&l), vec!["Sung words of the whole long song"]);
}

#[test]
fn lyric_events_win_over_text_events() {
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, note()), (0, txt(b"text1")), (10, txt(b"text2"))])
        .track(&[(0, lyr(b"sung"))])
        .build();
    assert_eq!(texts(&lyrics(&bytes)), vec!["sung"]);
}

#[test]
fn the_text_track_with_most_text_wins() {
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, note()), (0, txt(b"one"))])
        .track(&[
            (0, txt(b"a\r")),
            (10, txt(b"b\r")),
            (10, txt(b"c ")),
            (10, txt(b"d ")),
            (10, txt(b"e ")),
            (10, txt(b"f ")),
            (10, txt(b"g ")),
            (10, txt(b"h")),
        ])
        .build();
    assert_eq!(texts(&lyrics(&bytes)), vec!["a", "b", "c d e f g h"]);
}

#[test]
fn no_lyrics_gives_empty() {
    let l = lyrics(&file(&[(480, vec![0x80, 60, 0])]));
    assert!(l.is_empty());
    assert_eq!(l, Lyrics::default());
}

#[test]
fn line_at_and_reached_follow_the_tick() {
    let l = lyrics(&file(&[
        (480, lyr(b"a")),
        (480, lyr(b"b\r")),
        (480, lyr(b"c")),
        (480, lyr(b"d")),
    ]));
    assert_eq!(l.line_at(0), None);
    assert_eq!(l.line_at(480), Some(0));
    assert_eq!(l.line_at(1439), Some(0));
    assert_eq!(l.line_at(1440), Some(1));
    assert_eq!(l.lines[0].reached(479), 0);
    assert_eq!(l.lines[0].reached(960), 2);
    assert_eq!(l.lines[1].reached(1500), 1);
}

#[test]
fn a_few_text_events_are_not_lyrics() {
    let few: Vec<(u32, Vec<u8>)> = (0..7)
        .map(|i| (10, txt(format!("w{i} ").as_bytes())))
        .collect();
    assert!(
        lyrics(&file(&few)).is_empty(),
        "a name, a code or untimed text"
    );
    let enough: Vec<(u32, Vec<u8>)> = (0..8)
        .map(|i| (10, txt(format!("w{i} ").as_bytes())))
        .collect();
    assert_eq!(lyrics(&file(&enough)).lines.len(), 1);
}

#[test]
fn headers_are_read_from_any_text_event() {
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, txt(b"@TTitle")), (0, txt(b"@TArtist"))])
        .track(&[(0, note()), (0, lyr(b"sung"))])
        .build();
    let l = lyrics(&bytes);
    assert_eq!(l.title.as_deref(), Some("Title"));
    assert_eq!(l.artist.as_deref(), Some("Artist"));
    assert_eq!(texts(&l), vec!["sung"]);
}

#[test]
fn a_song_without_breaks_is_split_into_short_lines() {
    let words: Vec<(u32, Vec<u8>)> = (0..60).map(|_| (10, lyr(b"word "))).collect();
    let l = lyrics(&file(&words));
    assert!(l.lines.len() > 3, "{}", l.lines.len());
    assert!(l.lines.iter().all(|l| l.text().chars().count() <= 48));
    let total: usize = l.lines.iter().map(|l| l.syllables.len()).sum();
    assert_eq!(total, 60);
}

#[test]
fn a_stray_lyric_does_not_hide_the_text_track() {
    let mut text: Vec<(u32, Vec<u8>)> = vec![(0, note())];
    text.extend((0..8).map(|i| (10, txt(format!("w{i} ").as_bytes()))));
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, lyr(b"@TTitle")), (0, lyr(b"Intro"))])
        .track(&text)
        .build();
    let l = lyrics(&bytes);
    assert_eq!(texts(&l), vec!["w0 w1 w2 w3 w4 w5 w6 w7"]);
    assert_eq!(l.title.as_deref(), Some("Title"));
}

#[test]
fn lyrics_on_two_tracks_are_not_merged() {
    let sung = [(0, lyr(b"Hel")), (10, lyr(b"lo"))];
    let mut first = vec![(0, note())];
    first.extend_from_slice(&sung);
    let bytes = SmfWriter::new(1, 480).track(&first).track(&sung).build();
    assert_eq!(texts(&lyrics(&bytes)), vec!["Hello"]);
}

#[test]
fn r56_the_melody_is_the_channel_the_lyrics_track_plays() {
    let words: Vec<(u32, Vec<u8>)> = vec![
        (0, vec![0x93, 67, 100]),
        (0, lyr(b"la ")),
        (240, vec![0x83, 67, 0]),
        (0, vec![0x93, 69, 100]),
        (0, lyr(b"la")),
        (240, vec![0x83, 69, 0]),
        (0, vec![0x92, 40, 100]),
        (240, vec![0x82, 40, 0]),
    ];
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, vec![0x90, 48, 100]), (960, vec![0x80, 48, 0])])
        .track(&words)
        .build();
    assert_eq!(lyrics(&bytes).melody, Some(3));
    // Words in a track of their own give no hint.
    let apart = SmfWriter::new(1, 480)
        .track(&[(0, vec![0x90, 48, 100]), (960, vec![0x80, 48, 0])])
        .track(&[(0, lyr(b"la ")), (240, lyr(b"la"))])
        .build();
    assert_eq!(lyrics(&apart).melody, None);
}
