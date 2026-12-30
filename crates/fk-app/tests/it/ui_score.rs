//! The score views (Phase 7 design §7.2).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;
use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_engine::score::SongScore;
use fk_engine::snapshot::{Front, SongChannel, SongInfo};
use fk_engine::telemetry_set as set;
use fk_engine::{SongRequest, SongState};
use fk_model::config::Config;
use fk_model::score::ScoreNote;

use crate::fake::{FakeController, harness, harness_sized, settle};

const Q: u64 = 480;

fn quarters(key: u8, bars: u64) -> Vec<ScoreNote> {
    (0..bars * 4)
        .map(|i| ScoreNote {
            start: i * Q,
            end: (i + 1) * Q,
            key,
        })
        .collect()
}

fn config(f: impl FnOnce(&mut Config)) -> Arc<Config> {
    let mut c = Config::default();
    f(&mut c);
    Arc::new(c)
}

/// A four-bar song: a low line on channel 1, the melody on channel 4.
fn with_song(fake: &FakeController, score: Option<SongScore>, show: bool) {
    let mut channels = vec![SongChannel::default(); 16];
    channels[0].has_notes = true;
    channels[3].has_notes = true;
    fake.set(|s| {
        s.song = Some(SongInfo {
            path: PathBuf::from("/songs/Ballad.mid"),
            name: "Ballad".to_owned(),
            bars: 4,
            channels,
            score: score.map(Arc::new),
            ..SongInfo::default()
        });
        s.front = Front::Song;
        s.song_ratio = 100;
        s.config = config(|c| c.score.show_song = show);
    });
    set::song_state(&fake.telemetry, SongState::Stopped as u32);
    set::song_bar(&fake.telemetry, 1);
    set::song_beat(&fake.telemetry, 1);
}

fn four_bars() -> SongScore {
    let mut channels = vec![Vec::new(); 16];
    channels[0] = quarters(48, 4);
    channels[3] = quarters(72, 4);
    SongScore {
        ticks_per_quarter: 480,
        meters: vec![(0, 4, 4)],
        keys: vec![(0, 0)],
        channels,
        melody: Some(3),
        length: 16 * Q,
    }
}

fn configs(fake: &FakeController) -> Vec<Config> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetConfig(c) => Some(*c),
            _ => None,
        })
        .collect()
}

#[test]
fn r55_the_score_button_switches_the_view_on() {
    let (mut h, fake) = harness();
    with_song(&fake, Some(four_bars()), false);
    h.run_steps(2);
    assert!(h.query_by_label("Score channel").is_none());
    h.get_by_label("Score").click();
    h.run_steps(2);
    assert!(configs(&fake).iter().any(|c| c.score.show_song));
}

#[test]
fn r56_the_score_opens_on_the_melody_and_lists_channels_with_notes() {
    let (mut h, fake) = harness();
    with_song(&fake, Some(four_bars()), true);
    h.run_steps(3);
    let combo = |h: &egui_kittest::Harness<'static, fk_app::ui::app::AppUi>| {
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Score channel")
            .value()
    };
    assert_eq!(combo(&h).as_deref(), Some("Channel 4 (melody)"));
    for bar in 1..=4 {
        assert!(
            h.query_by_label(&format!("Bar {bar}")).is_some(),
            "bar {bar}"
        );
    }
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Score channel")
        .click();
    h.run_steps(2);
    // Only the channels with notes are offered.
    assert!(h.query_by_label("Channel 2").is_none());
    h.get_by_label("Channel 1").click();
    h.run_steps(2);
    assert_eq!(combo(&h).as_deref(), Some("Channel 1"));
}

#[test]
fn r57_a_bar_click_moves_the_song_there_only_when_stopped() {
    let (mut h, fake) = harness();
    with_song(&fake, Some(four_bars()), true);
    h.run_steps(3);
    h.get_by_label("Bar 3").click();
    h.run_steps(2);
    let seeks = |fake: &FakeController| {
        fake.commands()
            .into_iter()
            .filter(|c| matches!(c, Command::Song(SongRequest::Seek(_))))
            .count()
    };
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Song(SongRequest::Seek(3))))
    );
    set::song_state(&fake.telemetry, SongState::Playing as u32);
    h.run_steps(2);
    let before = seeks(&fake);
    h.get_by_label("Bar 2").click();
    h.run_steps(2);
    assert_eq!(seeks(&fake), before);
}

#[test]
fn r55_a_song_without_quarter_notes_says_it_has_no_score() {
    let (mut h, fake) = harness();
    with_song(&fake, None, true);
    h.run_steps(2);
    assert!(h.query_by_label_contains("has no score").is_some());
}

#[test]
fn r58_the_live_staff_shows_with_the_chord_above() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    assert!(h.query_by_label("Live staff").is_some());
    h.get_by_label("Live staff").click();
    h.run_steps(2);
    assert!(configs(&fake).iter().any(|c| c.score.show_live));
    // C, E, G held; the chord code for C major is root 0 · 64 + 1.
    set::keys_low(&fake.telemetry, 1 << 60);
    set::keys_high(&fake.telemetry, (1 << (64 - 64)) | (1 << (67 - 64)));
    set::chord(&fake.telemetry, 1);
    h.run_steps(3);
    let without = h.query_all_by_label("C").count();
    fake.set(|s| s.config = config(|c| c.score.show_live = true));
    h.run_steps(3);
    // The live staff names the chord above it.
    assert_eq!(h.query_all_by_label("C").count(), without + 1);
    set::keys_low(&fake.telemetry, 0);
    set::keys_high(&fake.telemetry, 0);
    h.run_steps(3);
}

/// Every staff is whole, with its clefs and stems, above the keyboard: the
/// view's last row ends before the keyboard starts, and a bar's height is
/// its staff's, not what a scroll area left of it.
#[test]
fn the_score_is_never_cut() {
    let grand = || {
        let mut s = four_bars();
        s.channels[3] = quarters(48, 2);
        s.channels[3].extend(quarters(72, 4).into_iter().skip(8));
        s
    };
    for (w, height) in [
        (960.0, 640.0),
        (1280.0, 800.0),
        (1920.0, 1040.0),
        (2560.0, 1560.0),
    ] {
        for (what, score, least) in [("treble", four_bars(), 9.0), ("grand", grand(), 18.0)] {
            for live in [false, true] {
                let window = egui::vec2(w, height);
                let (mut h, fake) = harness_sized("en-US", window);
                with_song(&fake, Some(score.clone()), true);
                fake.set(|s| {
                    let mut c = (*s.config).clone();
                    c.score.show_live = live;
                    s.config = Arc::new(c);
                });
                settle(&mut h, window);
                let case = format!("{what} at {w} x {height}, live staff {live}");
                let bar = h.get_by_label("Bar 1").rect();
                let head = h
                    .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Score channel")
                    .rect();
                let board = h.get_by_label("On-screen keyboard").rect();
                assert!(bar.top() >= head.bottom(), "{case}: {bar:?} over {head:?}");
                assert!(
                    bar.bottom() <= board.top(),
                    "{case}: {bar:?} over {board:?}"
                );
                assert!(bar.height() >= least * 5.0, "{case}: too small, {bar:?}");
            }
        }
    }
}

/// A bar with more notes than a line has room for stays inside the line.
#[test]
fn a_crowded_bar_keeps_to_the_window() {
    let (mut h, fake) = harness();
    let mut score = four_bars();
    score.channels[3] = (0..128u64)
        .map(|i| ScoreNote {
            start: i * Q / 8,
            end: (i + 1) * Q / 8,
            key: 72,
        })
        .collect();
    with_song(&fake, Some(score), true);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.score.quantum = fk_model::config::Quantum::ThirtySecond;
        s.config = Arc::new(c);
    });
    h.run_steps(4);
    let bar = h.get_by_label("Bar 1").rect();
    assert!(bar.right() <= 1280.0, "{bar:?}");
}
