//! The read-out's fields: beat lights, section cells and levels in dB.

use fk_app::ui::format;
use fk_app::ui::readout::{beat_lights, section_cells};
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
    use fk_app::ui::readout::meter_beats;
    assert_eq!(meter_beats(Some(3), Some((4, 4))), 3);
    assert_eq!(meter_beats(Some(6), None), 6);
    assert_eq!(meter_beats(None, Some((3, 4))), 3);
    assert_eq!(meter_beats(None, None), 4);
    // A song without a meter yet counts four.
    assert_eq!(meter_beats(Some(0), Some((3, 4))), 4);
}

#[test]
fn a_long_text_is_cut_short_to_fit() {
    use fk_app::ui::readout::elide;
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
fn a_long_chord_shrinks_to_its_field() {
    use fk_app::ui::readout::chord_size;
    assert_eq!(chord_size(120.0, 166.0), 54.0);
    assert!((chord_size(332.0, 166.0) - 27.0).abs() < 0.01);
    // Never smaller than 20 points.
    assert_eq!(chord_size(2000.0, 166.0), 20.0);
}
