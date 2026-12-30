//! The read-out's fields: beat lights, section cells and levels in dB.

use fk_app::ui::display::{beat_lights, section_cells};
use fk_app::ui::format;
use fk_model::section::{BREAK, Section, Variation};

use Variation::{A, B, C, D};

#[test]
fn beat_lights_count_the_meter() {
    assert_eq!(beat_lights(4, 2), (4, Some(1)));
    assert_eq!(beat_lights(3, 1), (3, Some(0)));
    assert_eq!(beat_lights(6, 6), (6, Some(5)));
}

#[test]
fn a_beat_past_the_count_lights_the_last() {
    assert_eq!(beat_lights(3, 4), (3, Some(2)));
}

#[test]
fn stopped_no_beat_is_lit() {
    assert_eq!(beat_lights(4, 0), (4, None));
}

#[test]
fn the_count_stays_between_one_and_twelve() {
    assert_eq!(beat_lights(0, 1), (1, Some(0)));
    assert_eq!(beat_lights(16, 13), (12, Some(11)));
}

#[test]
fn section_cells_leave_out_fills_and_missing_sections() {
    let sections = [
        Section::Ending(B),
        Section::Main(B),
        BREAK,
        Section::Fill { from: A, to: A },
        Section::Intro(A),
        Section::Main(A),
        Section::Main(D),
    ];
    assert_eq!(
        section_cells(&sections),
        vec![
            Section::Intro(A),
            Section::Main(A),
            Section::Main(B),
            Section::Main(D),
            Section::Ending(B),
        ]
    );
    assert!(!section_cells(&sections).contains(&Section::Intro(C)));
}

#[test]
fn db_shows_the_gain_in_decibels() {
    assert_eq!(format::db(0.0), "−∞");
    assert_eq!(format::db(1.0), "0.0");
    assert_eq!(format::db(0.5), "−6.0");
    assert_eq!(format::db(2.0), "+6.0");
}

#[test]
fn a_song_in_front_lights_its_own_meter() {
    use fk_app::ui::display::meter_beats;
    assert_eq!(meter_beats(Some(3), Some((4, 4))), 3);
    assert_eq!(meter_beats(Some(6), None), 6);
    assert_eq!(meter_beats(None, Some((3, 4))), 3);
    assert_eq!(meter_beats(None, None), 4);
    // A song without a meter yet counts four.
    assert_eq!(meter_beats(Some(0), Some((3, 4))), 4);
}

#[test]
fn a_long_text_is_cut_short_to_fit() {
    use fk_app::ui::display::elide;
    let fits = |s: &str| s.chars().count() <= 8;
    assert_eq!(elide("Short", fits), "Short");
    assert_eq!(elide("My Favourite Song", fits), "My Favo…");
    assert_eq!(elide("Añoranza de verano", fits), "Añoranz…");
    // Nothing fits: only the ellipsis.
    assert_eq!(elide("Anything", |_| false), "…");
}

mod on_screen {
    use std::path::PathBuf;

    use egui_kittest::kittest::Queryable;
    use fk_engine::snapshot::{Front, SongInfo};

    use crate::fake::harness;

    #[test]
    fn a_long_song_name_moves_nothing() {
        let (mut h, fake) = harness();
        h.run_steps(2);
        let about = h.get_by_label("About Fauste Keys").rect();
        let name = "My Favourite Song (Live Version, Remastered 2024)";
        fake.set(|s| {
            s.song = Some(SongInfo {
                path: PathBuf::from(format!("/songs/{name}.mid")),
                name: name.to_owned(),
                title: Some(name.to_owned()),
                bars: 12,
                ..SongInfo::default()
            });
            s.front = Front::Song;
        });
        h.run_steps(2);
        let key = h.get_by_label(&format!("Song: {name}")).rect();
        assert!(key.width() <= 191.0, "song key {} wide", key.width());
        let moved = h.get_by_label("About Fauste Keys").rect();
        assert!(
            (moved.left() - about.left()).abs() < 0.5,
            "About moved from {about:?} to {moved:?}"
        );
    }
}

#[test]
fn the_chord_size_follows_the_display() {
    use fk_app::ui::display::chord_size;
    assert_eq!(chord_size(100.0, 200.0, 84.0), 84.0);
    assert!((chord_size(400.0, 200.0, 84.0) - 42.0).abs() < 0.01);
    assert_eq!(chord_size(4000.0, 200.0, 84.0), 20.0);
}

mod cockpit {
    use std::sync::Arc;

    use egui_kittest::kittest::{NodeT, Queryable};
    use fk_model::config::Config;
    use fk_model::registration::{Bank, Registration};

    use crate::fake::{FakeController, harness, harness_sized};

    type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;

    fn rect(h: &H, label: &str) -> egui::Rect {
        h.get_by_label(label).rect()
    }

    fn with_regs(fake: &FakeController) {
        let mut b = Bank::new("Friday gig");
        b.slots = vec![
            None,
            Some(Registration {
                name: "Ballad".to_owned(),
                ..Registration::default()
            }),
        ];
        fake.set(|s| {
            s.banks = Arc::new(vec![b]);
            s.recalled = Some(("Friday gig".to_owned(), 1));
        });
    }

    const WINDOW: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 800.0));

    fn assert_on_screen(h: &H) {
        let board = rect(h, "On-screen keyboard");
        for label in [
            "Start/Stop",
            "Panic",
            "Fill D",
            "Auto fill",
            "Style preset 4",
            "Registration 8 (empty)",
            "Stop pads",
            "Setlists…",
            "Master volume",
            "Right 1 volume",
            "About Fauste Keys",
        ] {
            let r = rect(h, label);
            assert!(WINDOW.contains_rect(r), "{label} at {r:?} is off screen");
            assert!(!r.intersects(board), "{label} at {r:?} covers the keyboard");
        }
        assert!(WINDOW.contains_rect(board), "keyboard at {board:?}");
    }

    #[test]
    fn the_cockpit_fits_1280_by_800() {
        let (mut h, fake) = harness();
        with_regs(&fake);
        h.run_steps(3);
        assert_on_screen(&h);
    }

    #[test]
    fn the_live_staff_keeps_everything_on_screen() {
        let (mut h, fake) = harness();
        with_regs(&fake);
        let mut cfg = Config::default();
        cfg.score.show_live = true;
        fake.set(|s| s.config = Arc::new(cfg));
        h.run_steps(4);
        assert_on_screen(&h);
    }

    #[test]
    fn the_panel_leaves_no_band_under_the_keyboard() {
        let (mut h, _fake) = harness();
        h.run_steps(3);
        let board = rect(&h, "On-screen keyboard");
        let status = rect(&h, "Computer keyboard");
        assert!(
            status.top() - board.bottom() < 50.0,
            "keyboard ends at {}, status bar at {}",
            board.bottom(),
            status.top()
        );
    }

    #[test]
    fn the_transport_keys_keep_to_their_block() {
        let (mut h, fake) = harness();
        with_regs(&fake);
        h.run_steps(3);
        let keys = [
            "Accompaniment",
            "Sync start",
            "Sync stop",
            "Harmony",
            "Start/Stop",
            "Tempo down",
            "Tap tempo",
            "Tempo up",
            "Transpose down",
            "Transpose up",
        ]
        .map(|l| (l, h.get_by_label(l).rect()));
        let bank = h.get_by_label("Right 1 volume").rect();
        for (i, (a, ra)) in keys.iter().enumerate() {
            assert!(
                ra.right() < bank.left() - 12.0,
                "{a} {ra:?} reaches the bank"
            );
            for (b, rb) in keys.iter().skip(i + 1) {
                assert!(!ra.intersects(*rb), "{a} {ra:?} overlaps {b} {rb:?}");
            }
        }
    }

    #[test]
    fn the_faders_are_even() {
        let (mut h, _fake) = harness();
        h.run_steps(3);
        let names = [
            "Rhythm 1 volume",
            "Rhythm 2 volume",
            "Bass volume",
            "Chord 1 volume",
            "Chord 2 volume",
            "Pad volume",
            "Phrase 1 volume",
            "Phrase 2 volume",
        ];
        let rects: Vec<egui::Rect> = names.iter().map(|n| rect(&h, n)).collect();
        let kbd = rect(&h, "Right 1 volume");
        let gap = rects[1].left() - rects[0].left();
        for w in rects.windows(2) {
            assert!(
                (w[0].height() - kbd.height()).abs() < 1.0,
                "{w:?} vs {kbd:?}"
            );
            assert!(((w[1].left() - w[0].left()) - gap).abs() < 1.0, "{w:?}");
        }
        assert!(gap >= 44.0, "columns {gap} apart");
    }

    #[test]
    fn the_display_shows_the_recalled_registration_and_the_tiles() {
        let (mut h, fake) = harness();
        with_regs(&fake);
        h.run_steps(3);
        assert!(h.query_by_label_contains("Reg 2 · Ballad").is_some());
        for label in [
            "Previous sound for Right 1",
            "Next sound for Left",
            "Right 1 effect: none",
            "Right 2 arpeggiator: off",
        ] {
            assert!(h.query_by_label(label).is_some(), "{label}");
        }
        // The tiles sit in the display, between the two wings.
        let tile = h.get_by_label_contains("Right 1 sound").rect();
        let style_wing = rect(&h, "Main D");
        let perf_wing = rect(&h, "Stop pads");
        assert!(tile.left() > style_wing.right(), "{tile:?}");
        assert!(tile.right() < perf_wing.left(), "{tile:?}");
    }

    /// Every button and slider, named, with its rect.
    fn controls(h: &H) -> Vec<(String, egui::Rect)> {
        use egui::accesskit::Role;
        let mut all = Vec::new();
        for role in [Role::Button, Role::Slider, Role::CheckBox] {
            for n in h.query_all_by_role(role) {
                let label = n.accesskit_node().label().unwrap_or_default();
                all.push((label, n.rect()));
            }
        }
        all
    }

    /// No two controls overlap, and none leaves the window, the display's
    /// part tiles apart (their keys sit on them).
    fn assert_no_overlap(h: &H, window: egui::Vec2, case: &str) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, window).expand(0.5);
        let all = controls(h);
        for (i, (a, ra)) in all.iter().enumerate() {
            assert!(
                screen.contains_rect(*ra),
                "{case}: {a} {ra:?} leaves the window"
            );
            for (b, rb) in all.iter().skip(i + 1) {
                // A part tile's keys sit wholly on it.
                if ra.contains_rect(*rb) || rb.contains_rect(*ra) {
                    continue;
                }
                let o = ra.intersect(*rb);
                assert!(
                    o.width() <= 0.5 || o.height() <= 0.5,
                    "{case}: {a} {ra:?} overlaps {b} {rb:?}"
                );
            }
        }
    }

    fn long_names(fake: &FakeController) {
        let mut b = Bank::new("A bank with a long name for the gig");
        b.slots = (1..=8)
            .map(|n| {
                Some(Registration {
                    name: format!("Registration {n} with a long name"),
                    ..Registration::default()
                })
            })
            .collect();
        fake.set(|s| {
            s.banks = Arc::new(vec![b]);
            s.recalled = Some(("A bank with a long name for the gig".to_owned(), 0));
        });
    }

    fn sixteen_channels(fake: &FakeController) {
        use fk_engine::snapshot::{Front, SongChannel, SongInfo};
        let channels = vec![
            SongChannel {
                has_notes: true,
                sound: Some("Piano".to_owned()),
            };
            16
        ];
        fake.set(|s| {
            s.song = Some(SongInfo {
                name: "Ballad".to_owned(),
                bars: 12,
                channels,
                ..SongInfo::default()
            });
            s.front = Front::Song;
        });
    }

    fn live_staff(fake: &FakeController) {
        let mut cfg = Config::default();
        cfg.score.show_live = true;
        fake.set(|s| s.config = Arc::new(cfg));
    }

    #[test]
    fn no_two_controls_overlap() {
        let big = egui::vec2(1280.0, 800.0);
        let small = egui::vec2(960.0, 640.0);
        type Setup = fn(&FakeController);
        let cases: [(&str, &str, egui::Vec2, Setup); 9] = [
            ("en", "1280 sixteen channels", big, sixteen_channels),
            ("es-ES", "960 sixteen channels", small, sixteen_channels),
            ("en", "en 1280", big, with_regs),
            ("es-ES", "es 1280", big, with_regs),
            ("en", "long names", big, long_names),
            ("en", "live staff", big, live_staff),
            ("es-ES", "es live staff", big, live_staff),
            ("en", "en 960", small, with_regs),
            ("en", "960 live staff", small, live_staff),
        ];
        for (lang, case, size, setup) in cases {
            let (mut h, fake) = harness_sized(lang, size);
            setup(&fake);
            let seen = crate::fake::settle(&mut h, size);
            assert_no_overlap(&h, seen, case);
        }
    }
}

#[test]
fn the_beat_lights_keep_a_visible_width() {
    use fk_app::ui::display::light_row;
    // Room beside the bar: thirty points each, five apart.
    let r = light_row(300.0, 300.0, 4, 1.0);
    assert!(!r.below && r.width == 30.0 && r.gap == 5.0, "{r:?}");
    // No room beside it: they go under it, across the field.
    let r = light_row(28.0, 138.0, 4, 1.0);
    assert!(r.below && r.width == 30.0, "{r:?}");
    for (beside, below, n) in [(28.0, 138.0, 12), (10.0, 40.0, 12), (0.0, 60.0, 7)] {
        let r = light_row(beside, below, n, 1.0);
        let used = n as f32 * r.width + (n as f32 - 1.0) * r.gap;
        assert!(r.width >= 2.0, "{beside} {below} {n}: {r:?}");
        assert!(used <= if r.below { below } else { beside } + 0.01, "{r:?}");
    }
}

mod window_size {
    use egui_kittest::kittest::Queryable;
    use fk_app::ui::app::{Shown, zoom_for};

    use crate::fake::{harness_sized, settle};

    #[test]
    fn a_large_window_draws_everything_larger() {
        // The size the panel is designed for, and smaller ones, as it is.
        assert_eq!(zoom_for(egui::vec2(1280.0, 800.0), 1.0, Shown::Panel), 1.0);
        assert_eq!(zoom_for(egui::vec2(960.0, 640.0), 1.0, Shown::Panel), 1.0);
        assert!(zoom_for(egui::vec2(1920.0, 1040.0), 1.0, Shown::Panel) >= 1.15);
        assert!(zoom_for(egui::vec2(2560.0, 1560.0), 1.0, Shown::Panel) >= 1.7);
        // A window large one way only gains nothing from larger keys.
        assert_eq!(zoom_for(egui::vec2(3000.0, 800.0), 1.0, Shown::Panel), 1.0);
        // The staves need the room of the design size.
        assert!((zoom_for(egui::vec2(960.0, 640.0), 1.0, Shown::Staves) - 0.8).abs() < 0.01);
        // The stage view is read from farther.
        let stage = zoom_for(egui::vec2(1920.0, 1080.0), 1.0, Shown::Stage);
        assert!(stage >= 1.5, "{stage}");
        // The player's own scale multiplies it...
        assert_eq!(zoom_for(egui::vec2(1280.0, 800.0), 1.5, Shown::Panel), 1.5);
        assert!(
            zoom_for(egui::vec2(2560.0, 1560.0), 0.7, Shown::Panel)
                < zoom_for(egui::vec2(2560.0, 1560.0), 1.0, Shown::Panel)
        );
        // ...but the two together never leave less than the least window.
        let z = zoom_for(egui::vec2(2560.0, 1560.0), 2.0, Shown::Panel);
        assert!(1560.0 / z >= 640.0 && 2560.0 / z >= 960.0, "{z}");
        // A window of no size (minimised) changes nothing.
        assert_eq!(zoom_for(egui::Vec2::ZERO, 1.0, Shown::Staves), 1.0);
    }

    #[test]
    fn the_panel_fills_a_full_screen_window() {
        for size in [egui::vec2(1920.0, 1040.0), egui::vec2(2560.0, 1560.0)] {
            let (mut h, _fake) = harness_sized("en-US", size);
            let seen = settle(&mut h, size);
            let rect = |l: &str| h.get_by_label(l).rect();
            // The wings reach the fader bank: no band under their keys.
            let gap = rect("Accompaniment").top() - rect("Style preset 4").bottom();
            assert!(gap < 45.0, "{size:?}: {gap} points under the wing");
            // The bank's columns do not drift apart.
            let (a, b) = (rect("Rhythm 1 volume"), rect("Rhythm 2 volume"));
            assert!(b.left() - a.left() < 110.0, "{size:?}: {a:?} {b:?}");
            // The wings take their share of the width.
            let wing = rect("Fill D").right() - rect("Fill A").left();
            assert!(wing / seen.x > 0.2, "{size:?}: a wing {wing} of {}", seen.x);
        }
    }
}
