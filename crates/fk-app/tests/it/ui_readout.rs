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
