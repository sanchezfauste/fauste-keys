#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::snapshot::{Front, SongInfo};
use fk_engine::telemetry_set as set;
use fk_midi::{LyricLine, Lyrics, Syllable};

use crate::fake::{FakeController, harness};

fn line(ticks_words: &[(u64, &str)], paragraph: bool) -> LyricLine {
    LyricLine {
        syllables: ticks_words
            .iter()
            .map(|(tick, w)| Syllable {
                tick: *tick,
                text: (*w).to_owned(),
            })
            .collect(),
        paragraph,
    }
}

/// Four lines at ticks 480, 1440, 2400 and 3360.
fn lyrics() -> Lyrics {
    Lyrics {
        lines: vec![
            line(&[(480, "First "), (720, "line")], false),
            line(&[(1440, "Second "), (1680, "line")], false),
            line(&[(2400, "Third "), (2640, "line")], true),
            line(&[(3360, "Fourth "), (3600, "line")], false),
        ],
        ..Lyrics::default()
    }
}

fn with_song(fake: &FakeController, lyrics: Lyrics, title: Option<&str>) {
    fake.set(|s| {
        s.song = Some(SongInfo {
            name: "Ballad".to_owned(),
            title: title.map(str::to_owned),
            bars: 12,
            channels: vec![Default::default(); 16],
            lyrics: Arc::new(lyrics),
            ..SongInfo::default()
        });
        s.front = Front::Song;
        s.song_ratio = 100;
    });
    set::song_bar(&fake.telemetry, 1);
}

#[test]
fn the_current_and_next_lines_show() {
    let (mut h, fake) = harness();
    with_song(&fake, lyrics(), None);
    set::song_tick(&fake.telemetry, 1440);
    h.run_steps(2);
    assert!(h.query_by_label("Second line").is_some());
    assert!(h.query_by_label("Third line").is_some());
    assert!(h.query_by_label("First line").is_none());
}

#[test]
fn the_lyrics_show_on_the_display() {
    let (mut h, fake) = harness();
    with_song(&fake, lyrics(), None);
    set::song_tick(&fake.telemetry, 1440);
    h.run_steps(2);
    let line = h.get_by_label("Second line").rect();
    let tiles = h.get_by_label_contains("Right 1 sound").rect();
    let song_key = h.get_by_label_contains("Song:").rect();
    let bank = h.get_by_label("Right 1 volume").rect();
    // On the display's left half: right of the wing, left of the parts'
    // tiles, over the fader bank.
    assert!(line.left() > song_key.right(), "{line:?}");
    assert!(line.right() < tiles.left(), "{line:?}");
    assert!(line.bottom() < bank.top(), "{line:?}");
}

#[test]
fn before_the_first_line_it_shows_dimmed() {
    let (mut h, fake) = harness();
    with_song(&fake, lyrics(), None);
    set::song_tick(&fake.telemetry, 0);
    h.run_steps(2);
    assert!(h.query_by_label("First line").is_some());
    assert!(h.query_by_label("Second line").is_some());
}

#[test]
fn the_highlight_follows_the_tick_back() {
    let (mut h, fake) = harness();
    with_song(&fake, lyrics(), None);
    set::song_tick(&fake.telemetry, 2400);
    h.run_steps(2);
    assert!(h.query_by_label("Third line").is_some());
    set::song_tick(&fake.telemetry, 500);
    h.run_steps(2);
    assert!(h.query_by_label("First line").is_some());
    assert!(h.query_by_label("Fourth line").is_none());
}

#[test]
fn no_lyrics_no_panel() {
    let (mut h, fake) = harness();
    with_song(&fake, Lyrics::default(), None);
    h.run_steps(2);
    assert!(h.query_by_label("Lyrics").is_none());
    with_song(&fake, lyrics(), None);
    fake.set(|s| s.front = Front::Style);
    h.run_steps(2);
    assert!(h.query_by_label("Lyrics").is_none());
    assert!(h.query_by_label("First line").is_none());
    fake.set(|s| s.front = Front::Song);
    h.run_steps(2);
    assert!(h.query_by_label("Lyrics").is_some());
}

#[test]
fn the_title_replaces_the_file_name() {
    let (mut h, fake) = harness();
    with_song(&fake, lyrics(), Some("Song title"));
    h.run_steps(2);
    assert!(h.query_by_label("Song title").is_some());
    assert!(h.query_by_label("Ballad").is_none());
}

#[test]
fn stage_shows_the_lyrics_large() {
    let (mut h, fake) = harness();
    with_song(&fake, lyrics(), None);
    set::song_tick(&fake.telemetry, 1440);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = Arc::new(c);
    });
    h.run_steps(3);
    assert!(h.query_by_label("Second line").is_some());
}
