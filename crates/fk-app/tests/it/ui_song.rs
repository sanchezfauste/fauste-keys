#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_engine::snapshot::{Front, SongChannel, SongInfo};
use fk_engine::telemetry_set as set;
use fk_engine::{SongRequest, SongState};
use fk_model::control::ControlAction;

use crate::fake::{FakeController, harness, harness_sized};

fn sent(fake: &FakeController, r: SongRequest) -> bool {
    fake.commands()
        .iter()
        .any(|c| matches!(c, Command::Song(x) if *x == r))
}

/// "Ballad", 12 bars, notes on channels 1 and 10, in front, stopped.
pub fn with_song(fake: &FakeController) {
    let mut channels = vec![SongChannel::default(); 16];
    channels[0] = SongChannel {
        has_notes: true,
        sound: Some("Piano".to_owned()),
    };
    channels[9] = SongChannel {
        has_notes: true,
        sound: Some("Standard kit".to_owned()),
    };
    fake.set(|s| {
        s.song = Some(SongInfo {
            path: PathBuf::from("/songs/Ballad.mid"),
            name: "Ballad".to_owned(),
            bars: 12,
            channels,
            ..SongInfo::default()
        });
        s.front = Front::Song;
        s.song_ratio = 100;
    });
    set::song_state(&fake.telemetry, SongState::Stopped as u32);
    set::song_bar(&fake.telemetry, 1);
    set::song_beat(&fake.telemetry, 1);
}

#[test]
fn song_panel_replaces_the_sections_when_the_song_is_in_front() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Bar 1 / 12").is_some());
    assert!(h.query_by_label_contains("Main A").is_none());
    fake.set(|s| s.front = Front::Style);
    h.run_steps(2);
    // Stopped, Main A is the variation selected.
    assert!(h.query_by_label("Main A, selected").is_some());
    assert!(h.query_by_label_contains("Bar 1 / 12").is_none());
}

#[test]
fn play_button_sends_play_pause() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    h.get_by_label("Play").click();
    h.run_steps(2);
    assert!(sent(&fake, SongRequest::PlayPause));
    set::song_state(&fake.telemetry, SongState::Playing as u32);
    h.run_steps(2);
    assert!(h.query_by_label("Pause").is_some());
}

#[test]
fn transport_buttons_send_their_requests() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    h.get_by_label("Stop").click();
    h.get_by_label("Previous bar").click();
    h.get_by_label("Next bar").click();
    h.run_steps(2);
    for r in [
        SongRequest::Stop,
        SongRequest::BarBack,
        SongRequest::BarForward,
    ] {
        assert!(sent(&fake, r), "{r:?}");
    }
}

#[test]
fn channel_strip_shows_only_channels_with_notes_and_mutes() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    assert!(h.query_by_label("Mute channel 1").is_some());
    assert!(h.query_by_label("Mute channel 10").is_some());
    assert!(h.query_by_label("Mute channel 2").is_none());
    assert!(h.query_by_label_contains("Piano").is_some());
    h.get_by_label("Mute channel 10").click();
    h.get_by_label("Solo channel 1").click();
    h.run_steps(2);
    assert!(sent(&fake, SongRequest::SetMute(9, true)));
    assert!(sent(&fake, SongRequest::SetSolo(0, true)));
}

#[test]
fn tempo_buttons_send_the_ratio() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Tempo 100 %").is_some());
    h.get_by_label("Song tempo up").click();
    h.get_by_label("Song tempo down").click();
    h.run_steps(2);
    assert!(sent(&fake, SongRequest::SetTempoRatio(101)));
    assert!(sent(&fake, SongRequest::SetTempoRatio(99)));
}

#[test]
fn back_to_the_style_sends_a_section_action() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    h.get_by_label("Back to the style").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::ShowStyle))
    );
    assert!(
        !fake
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::Variation(_))))
    );
}

#[test]
fn header_song_button_opens_the_library_on_songs() {
    let (mut h, fake) = harness();
    h.get_by_label("Song…").click();
    h.run_steps(2);
    assert!(
        h.query_by_role_and_label(egui::accesskit::Role::TextInput, "Search songs")
            .is_some()
    );
    assert!(fake.requests().is_empty(), "{:?}", fake.requests());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    with_song(&fake);
    h.run_steps(2);
    assert!(h.query_by_label("Song: Ballad").is_some());
}

#[test]
fn stage_shows_the_song_position_when_in_front() {
    let (mut h, fake) = harness();
    with_song(&fake);
    set::song_bar(&fake.telemetry, 5);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = std::sync::Arc::new(c);
    });
    h.run_steps(3);
    assert!(h.query_by_label_contains("Bar 5 / 12").is_some());
    assert!(h.query_by_label("Play").is_some());
    assert!(h.query_by_label("Main A").is_none());
}

#[test]
fn a_click_on_the_position_seeks_once() {
    let (mut h, fake) = harness();
    with_song(&fake);
    h.run_steps(2);
    h.get_by_label("Song position").click();
    h.run_steps(3);
    let seeks = fake
        .commands()
        .iter()
        .filter(|c| matches!(c, Command::Song(SongRequest::Seek(_))))
        .count();
    assert_eq!(seeks, 1);
}

#[test]
fn a_song_in_front_shows_its_channels_in_the_bank() {
    let (mut h, fake) = harness();
    with_song(&fake);
    fake.set(|s| {
        if let Some(song) = s.song.as_mut() {
            for c in &mut song.channels {
                c.has_notes = true;
            }
        }
    });
    h.run_steps(2);
    let volumes = h.get_by_label("Keyboard volume").rect();
    let right2 = h.get_by_label("Right 2 volume").rect();
    let mut faders: Vec<egui::Rect> = (1..=16)
        .map(|n| h.get_by_label(&format!("Channel {n} volume")).rect())
        .collect();
    faders.sort_by(|a, b| a.left().total_cmp(&b.left()));
    // All sixteen sit between the keyboard parts and the volumes, in
    // order, none over another.
    assert!(faders[0].left() > right2.right(), "{:?}", faders[0]);
    assert!(faders[15].right() < volumes.left(), "{:?}", faders[15]);
    for w in faders.windows(2) {
        assert!(w[1].left() >= w[0].right(), "{w:?}");
    }
}

#[test]
fn a_narrow_window_pages_the_song_channels() {
    let (mut h, fake) = harness_sized("en", egui::vec2(960.0, 640.0));
    with_song(&fake);
    fake.set(|s| {
        if let Some(song) = s.song.as_mut() {
            for c in &mut song.channels {
                c.has_notes = true;
            }
        }
    });
    h.run_steps(2);
    let volumes = h.get_by_label("Keyboard volume").rect();
    let right2 = h.get_by_label("Right 2 volume").rect();
    let shown = |h: &crate::ui_song::H| -> Vec<(u8, egui::Rect)> {
        (1..=16u8)
            .filter_map(|n| {
                h.query_by_label(&format!("Channel {n} volume"))
                    .map(|node| (n, node.rect()))
            })
            .collect()
    };
    let first = shown(&h);
    assert!(first.len() < 16 && first.first().map(|c| c.0) == Some(1));
    for (_, r) in &first {
        assert!(
            r.left() > right2.right() && r.right() < volumes.left(),
            "{r:?}"
        );
    }
    assert!(h.query_by_label("Previous song channels").is_some());
    for _ in 0..4 {
        h.get_by_label("Next song channels").click();
        h.run_steps(1);
    }
    let last = shown(&h);
    assert_eq!(last.last().map(|c| c.0), Some(16));
    for (_, r) in &last {
        assert!(r.right() < volumes.left(), "{r:?}");
    }
}

type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;
