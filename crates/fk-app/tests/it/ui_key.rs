//! The panel keys' light windows follow the state they show.

use fk_app::ui::key::{Beat, Look, lamp_color};
use fk_app::ui::theme;

const ON_BEAT: Beat = Beat {
    phase: 0.1,
    downbeat: false,
};
const OFF_BEAT: Beat = Beat {
    phase: 0.7,
    downbeat: false,
};

#[test]
fn a_plain_key_has_a_dark_window() {
    assert_eq!(lamp_color(Look::Plain, ON_BEAT), None);
}

#[test]
fn steady_states_light_their_colour() {
    for beat in [ON_BEAT, OFF_BEAT] {
        assert_eq!(lamp_color(Look::Lit, beat), Some(theme::LIT));
        assert_eq!(lamp_color(Look::On, beat), Some(theme::ON));
        assert_eq!(lamp_color(Look::Muted, beat), Some(theme::MUTED));
        assert_eq!(lamp_color(Look::Solo, beat), Some(theme::SOLO));
    }
}

#[test]
fn pending_and_waiting_blink_with_the_beat() {
    assert_eq!(lamp_color(Look::Pending, ON_BEAT), Some(theme::PENDING));
    assert_eq!(lamp_color(Look::Pending, OFF_BEAT), None);
    assert_eq!(lamp_color(Look::Waiting, ON_BEAT), Some(theme::ON));
    assert_eq!(lamp_color(Look::Waiting, OFF_BEAT), None);
}

#[test]
fn start_stop_runs_red_and_flashes_the_downbeat_in_the_accent() {
    let down = Beat {
        downbeat: true,
        ..ON_BEAT
    };
    assert_eq!(lamp_color(Look::Beat, down), Some(theme::ACCENT));
    assert_eq!(lamp_color(Look::Beat, ON_BEAT), Some(theme::RUNNING));
    let dim = lamp_color(Look::Beat, OFF_BEAT).expect("lit between beats");
    assert_ne!(dim, theme::RUNNING);
}

#[test]
fn selected_is_a_steady_dim_green() {
    for beat in [ON_BEAT, OFF_BEAT] {
        assert_eq!(
            lamp_color(Look::Selected, beat),
            Some(theme::LIT.gamma_multiply(0.4))
        );
    }
}
