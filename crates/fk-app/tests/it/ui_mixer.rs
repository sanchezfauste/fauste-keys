#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The part mixer on screen: faders on the style parts and song channels,
//! and the Reset buttons.

use std::path::PathBuf;

use egui_kittest::kittest::{NodeT, Queryable};
use fk_engine::conductor::Command;
use fk_engine::snapshot::{Front, SongChannel, SongInfo};
use fk_engine::telemetry_set as set;
use fk_model::mixer::MixTarget;
use fk_model::zones::KeyboardPart;

use crate::fake::{FakeController, harness};

fn mixes(fake: &FakeController) -> Vec<(MixTarget, Option<u8>)> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetMixVolume { target, value } => Some((target, value)),
            _ => None,
        })
        .collect()
}

fn drag_up(h: &mut egui_kittest::Harness<'_, fk_app::ui::app::AppUi>, label: &str) {
    let r = h.get_by_label(label).rect();
    h.drag_at(egui::pos2(r.center().x, r.bottom() - 2.0));
    h.run_steps(1);
    for i in 1..=4 {
        h.hover_at(egui::pos2(
            r.center().x,
            r.bottom() - 2.0 - r.height() * i as f32 / 8.0,
        ));
        h.run_steps(1);
    }
    h.drop_at(egui::pos2(r.center().x, r.center().y));
    h.run_steps(1);
}

#[test]
fn a_style_fader_shows_the_files_volume() {
    let (mut h, fake) = harness();
    set::style_volumes(&fake.telemetry, 72 << 40);
    h.run_steps(2);
    let pad = h.get_by_label("Pad volume");
    assert_eq!(pad.accesskit_node().numeric_value(), Some(72.0));
}

#[test]
fn a_style_fader_sends_an_override() {
    let (mut h, fake) = harness();
    drag_up(&mut h, "Bass volume");
    let sent = mixes(&fake);
    assert!(
        sent.iter()
            .any(|(t, v)| *t == MixTarget::Style(2) && v.is_some()),
        "{sent:?}"
    );
}

#[test]
fn double_click_clears_an_override() {
    let (mut h, fake) = harness();
    fake.set(|s| s.style_overrides[2] = Some(40));
    h.run_steps(2);
    h.get_by_label("Bass volume").click();
    h.run_steps(1);
    h.get_by_label("Bass volume").click();
    h.run_steps(2);
    assert!(
        mixes(&fake).contains(&(MixTarget::Style(2), None)),
        "{:?}",
        mixes(&fake)
    );
}

#[test]
fn the_style_reset_is_enabled_only_with_an_override() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    let reset = "Reset the style part volumes";
    assert!(h.get_by_label(reset).accesskit_node().is_disabled());
    fake.set(|s| s.style_overrides[5] = Some(10));
    h.run_steps(2);
    assert!(!h.get_by_label(reset).accesskit_node().is_disabled());
    h.get_by_label(reset).click();
    h.run_steps(1);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::ResetMix { song: false }))
    );
}

#[test]
fn the_keyboard_reset_restores_the_default_volumes() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    let reset = "Reset the keyboard part volumes";
    assert!(h.get_by_label(reset).accesskit_node().is_disabled());
    fake.set(|s| s.part_volumes[1] = 50);
    h.run_steps(2);
    h.get_by_label(reset).click();
    h.run_steps(1);
    let parts: Vec<_> = fake
        .commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetPartVolume { part, value: 100 } => Some(part),
            _ => None,
        })
        .collect();
    assert_eq!(
        parts,
        [
            KeyboardPart::Right1,
            KeyboardPart::Right2,
            KeyboardPart::Left
        ]
    );
}

fn with_song(fake: &FakeController) {
    let mut channels = vec![SongChannel::default(); 16];
    channels[2] = SongChannel {
        has_notes: true,
        sound: Some("Piano".to_owned()),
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
}

#[test]
fn a_song_channel_fader_sends_an_override() {
    let (mut h, fake) = harness();
    with_song(&fake);
    set::song_volumes_low(&fake.telemetry, 70 << 16);
    h.run_steps(2);
    let node = h.get_by_label("Channel 3 volume");
    assert_eq!(node.accesskit_node().numeric_value(), Some(70.0));
    drag_up(&mut h, "Channel 3 volume");
    assert!(
        mixes(&fake)
            .iter()
            .any(|(t, v)| *t == MixTarget::Song(2) && v.is_some())
    );
}

#[test]
fn the_song_reset_sends_reset_mix() {
    let (mut h, fake) = harness();
    with_song(&fake);
    fake.set(|s| s.song_overrides[2] = Some(30));
    h.run_steps(2);
    h.get_by_label("Reset the song channel volumes").click();
    h.run_steps(1);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::ResetMix { song: true }))
    );
}

#[test]
fn each_global_volume_is_named_in_the_strip_display_under_its_fader() {
    let (h, _) = harness();
    let mut faders = Vec::new();
    for (name, short) in [("Keyboard", "KBD"), ("Style", "STYLE"), ("Master", "MAIN")] {
        let fader = h.get_by_label(&format!("{name} volume")).rect();
        // Its name sits in the strip display under it, centred on it.
        let named = h.get_all_by_label(short).any(|n| {
            let r = n.rect();
            (r.center().x - fader.center().x).abs() <= 4.0
                && r.top() >= fader.bottom() - 1.0
                && r.top() - fader.bottom() < 16.0
        });
        assert!(named, "{short} is not under its fader {fader:?}");
        faders.push(fader);
    }
    for pair in faders.windows(2) {
        let gap = pair[1].left() - pair[0].right();
        assert!(gap >= 8.0, "faders {gap} points apart");
    }
}
