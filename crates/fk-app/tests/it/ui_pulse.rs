//! The panel's lamps blink with the style's beat.

use fk_app::ui::pulse::{Pulse, lamp};

#[test]
fn the_pulse_follows_the_beat_while_the_style_plays() {
    let mut p = Pulse::default();
    // 120 BPM: half a second a beat.
    assert_eq!(p.update(10.0, 3, 1, 12000), 0.0, "a beat starts now");
    assert!((p.update(10.25, 3, 1, 12000) - 0.5).abs() < 1e-6);
    assert!(p.downbeat());
    assert_eq!(
        p.update(10.5, 3, 2, 12000),
        0.0,
        "the next beat restarts it"
    );
    assert!(!p.downbeat());
    let late = p.update(11.4, 3, 2, 12000);
    assert!(late < 1.0, "a late beat waits at the end: {late}");
}

#[test]
fn stopped_the_pulse_runs_at_the_style_tempo() {
    let mut p = Pulse::default();
    assert!((p.update(0.25, 0, 0, 12000) - 0.5).abs() < 1e-6);
    assert!(p.update(1.0, 0, 0, 6000).abs() < 1e-6);
    assert!(!p.downbeat());
    // No tempo yet: 120 BPM.
    assert!((p.update(0.25, 0, 0, 0) - 0.5).abs() < 1e-6);
}

#[test]
fn a_lamp_is_on_for_the_first_half_of_each_beat() {
    assert!(lamp(0.0));
    assert!(lamp(0.49));
    assert!(!lamp(0.5));
    assert!(!lamp(0.99));
}
