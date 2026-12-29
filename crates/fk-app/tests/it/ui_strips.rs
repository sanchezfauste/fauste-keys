//! The keyboard parts' channel strips: stepping through the sounds.

use fk_app::ui::picker::{Entry, Family, group, position, step};
use fk_model::control::SoundChoice;

fn entry(program: u8, name: &str) -> Entry {
    Entry {
        source: "gm.sf2".into(),
        bank: 0,
        program,
        name: name.into(),
    }
}

/// Two pianos (family 0), then two brass (family 7).
fn list() -> Vec<Entry> {
    vec![
        entry(56, "Trumpet"),
        entry(1, "Bright Piano"),
        entry(0, "Grand Piano"),
        entry(57, "Trombone"),
    ]
}

fn choice(program: u8) -> SoundChoice {
    SoundChoice {
        source: "gm.sf2".into(),
        bank: 0,
        program,
    }
}

#[test]
fn step_goes_to_the_next_preset() {
    let all = list();
    let groups = group(&all, &[], "");
    let next = step(&groups, Some(&choice(0)), true).expect("a next sound");
    assert_eq!(next.name, "Bright Piano");
    let back = step(&groups, Some(&choice(1)), false).expect("a previous sound");
    assert_eq!(back.name, "Grand Piano");
}

#[test]
fn step_crosses_the_family_boundary() {
    let all = list();
    let groups = group(&all, &[], "");
    let next = step(&groups, Some(&choice(1)), true).expect("the next family");
    assert_eq!(next.name, "Trumpet");
    let back = step(&groups, Some(&choice(56)), false).expect("the family before");
    assert_eq!(back.name, "Bright Piano");
}

#[test]
fn step_stops_at_the_ends() {
    let all = list();
    let groups = group(&all, &[], "");
    assert!(step(&groups, Some(&choice(57)), true).is_none());
    assert!(step(&groups, Some(&choice(0)), false).is_none());
}

#[test]
fn step_from_an_unknown_sound_takes_the_first_or_the_last() {
    let all = list();
    let groups = group(&all, &[], "");
    assert_eq!(
        step(&groups, None, true).map(|e| e.name.as_str()),
        Some("Grand Piano")
    );
    assert_eq!(
        step(&groups, None, false).map(|e| e.name.as_str()),
        Some("Trombone")
    );
    let elsewhere = SoundChoice {
        source: "other.sf2".into(),
        ..choice(0)
    };
    assert_eq!(
        step(&groups, Some(&elsewhere), true).map(|e| e.name.as_str()),
        Some("Grand Piano")
    );
}

#[test]
fn position_counts_within_the_family() {
    let all = list();
    let groups = group(&all, &[], "");
    assert_eq!(position(&groups, &choice(57)), Some((Family::Gm(7), 2, 2)));
    assert_eq!(position(&groups, &choice(0)), Some((Family::Gm(0), 1, 2)));
    assert_eq!(position(&groups, &choice(30)), None);
}

mod on_screen {
    use egui_kittest::kittest::Queryable;
    use fk_engine::conductor::Command;
    use fk_engine::snapshot::SourceInfo;
    use fk_model::control::SoundChoice;
    use fk_model::transport::Request;
    use fk_model::zones::KeyboardPart;

    use crate::fake::{FakeController, harness};

    fn sounds(fake: &FakeController) -> Vec<(KeyboardPart, SoundChoice)> {
        fake.commands()
            .into_iter()
            .filter_map(|c| match c {
                Command::SetKeyboardSound { part, sound } => Some((part, sound)),
                _ => None,
            })
            .collect()
    }

    fn with_sources(fake: &FakeController) {
        fake.set(|s| {
            s.sources = vec![SourceInfo {
                presets: vec![
                    (0, 0, "Grand Piano".to_owned()),
                    (0, 1, "Bright Piano".to_owned()),
                    (0, 56, "Trumpet".to_owned()),
                ],
                path: std::path::PathBuf::from("/sounds/gm.sf2"),
                name: "gm.sf2".into(),
                memory: 0,
                warnings: 0,
            }];
            let mut cfg = (*s.config).clone();
            cfg.sound.keyboard[0] = Some(SoundChoice {
                source: "gm.sf2".into(),
                bank: 0,
                program: 1,
            });
            s.keyboard_choices[0].clone_from(&cfg.sound.keyboard[0]);
            s.config = std::sync::Arc::new(cfg);
        });
    }

    /// A first start: nothing chosen, the part plays its default.
    fn with_the_default_sound(fake: &FakeController) {
        with_sources(fake);
        fake.set(|s| {
            s.config = std::sync::Arc::default();
            s.keyboard_choices[0] = Some(SoundChoice {
                source: "gm.sf2".into(),
                bank: 0,
                program: 0,
            });
        });
    }

    #[test]
    fn a_default_sound_shows_its_family() {
        let (mut h, fake) = harness();
        with_the_default_sound(&fake);
        h.run_steps(2);
        assert!(h.query_by_label_contains("Piano · 1 / 2").is_some());
    }

    #[test]
    fn the_arrow_steps_from_the_default_sound() {
        let (mut h, fake) = harness();
        with_the_default_sound(&fake);
        h.run_steps(2);
        h.get_by_label("Next sound for Right 1").click();
        h.run_steps(2);
        let sent = sounds(&fake);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].1.program, 1);
    }

    #[test]
    fn the_strip_arrow_sends_the_next_sound() {
        let (mut h, fake) = harness();
        with_sources(&fake);
        h.run_steps(2);
        h.get_by_label("Next sound for Right 1").click();
        h.run_steps(2);
        let sent = sounds(&fake);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].0, KeyboardPart::Right1);
        assert_eq!(sent[0].1.program, 56);
    }

    #[test]
    fn the_strip_shows_the_family_position() {
        let (mut h, fake) = harness();
        with_sources(&fake);
        h.run_steps(2);
        assert!(h.query_by_label_contains("Piano · 2 / 2").is_some());
    }

    #[test]
    fn the_solo_key_sends_toggle_solo() {
        let (mut h, fake) = harness();
        h.run_steps(2);
        h.get_by_label("Solo Bass").click();
        h.run_steps(2);
        assert!(
            fake.commands()
                .iter()
                .any(|c| matches!(c, Command::Transport(Request::ToggleSolo(2))))
        );
    }

    #[test]
    fn a_soloed_part_is_named_soloed() {
        let (mut h, fake) = harness();
        fake.set(|s| s.transport.solos = 0b100);
        h.run_steps(2);
        assert!(h.query_by_label("Bass, soloed").is_some());
        assert!(h.query_by_label("Solo Bass").is_none());
    }

    /// With the staves shown the tiles are low: the sound's place still
    /// keeps clear of the octave keys and the arrows.
    #[test]
    fn the_position_never_covers_a_key() {
        for live_staff in [false, true] {
            let (mut h, fake) = harness();
            with_sources(&fake);
            if live_staff {
                fake.set(|s| {
                    let mut cfg = (*s.config).clone();
                    cfg.score.show_live = true;
                    s.config = std::sync::Arc::new(cfg);
                });
            }
            h.run_steps(3);
            let line = h.get_by_label("Piano · 2 / 2").rect();
            for key in [
                "Right 1 octave down",
                "Next sound for Right 1",
                "Previous sound for Right 1",
            ] {
                let key = h.get_by_label(key).rect();
                assert!(
                    !line.intersects(key),
                    "staff {live_staff}: {line:?} covers {key:?}"
                );
            }
        }
    }
}
