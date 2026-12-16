//! The organ's settings (Phase 7 design §7.3, R59).

use fk_model::organ::{OrganSettings, Scanner, drawbar_gain};

#[test]
fn r59_drawbar_steps_are_three_decibels() {
    assert_eq!(drawbar_gain(0), 0.0);
    assert!((drawbar_gain(8) - 1.0).abs() < 1e-6);
    let db = |l| 20.0 * drawbar_gain(l).log10();
    assert!((db(7) + 3.0).abs() < 1e-4);
    assert!((db(1) + 21.0).abs() < 1e-4);
    assert_eq!(drawbar_gain(200), drawbar_gain(8));
}

#[test]
fn r59_settings_are_brought_into_range() {
    let mut o = OrganSettings {
        drawbars: [9, 0, 8, 255, 0, 0, 0, 0, 1],
        click: 200,
        scanner: Scanner::Chorus(7),
        ..OrganSettings::default()
    };
    o.sanitize();
    assert_eq!(o.drawbars, [8, 0, 8, 8, 0, 0, 0, 0, 1]);
    assert_eq!((o.click, o.scanner), (100, Scanner::Chorus(3)));
}
