use fk_model::config::Config;
use fk_model::control::{
    ActionState, Binding, ControlAction, ControlInput, ControlSource, Shortcut, SoundChoice,
    Switch, bind_control, bind_key, control_owner, default_bindings, default_control, default_key,
    default_shortcuts, key_owner,
};
use fk_model::section::Variation;
use fk_model::transport::Request;

fn state() -> ActionState {
    ActionState {
        tempo: 12_000,
        accompaniment: true,
        sync_start: false,
        sync_stop: false,
    }
}

#[test]
fn next_variation_and_toggles_map_to_requests() {
    let s = state();
    assert_eq!(
        ControlAction::NextVariation.request(&s),
        Some(Request::NextVariation)
    );
    assert_eq!(
        ControlAction::Variation(Variation::C).request(&s),
        Some(Request::Variation(Variation::C))
    );
    assert_eq!(
        ControlAction::Accompaniment.request(&s),
        Some(Request::Accompaniment(false))
    );
    assert_eq!(
        ControlAction::SyncStart.request(&s),
        Some(Request::SyncStart)
    );
    assert_eq!(
        ControlAction::SyncStop.request(&s),
        Some(Request::SetSyncStop(true))
    );
    assert_eq!(
        ControlAction::TransposeDown.request(&s),
        Some(Request::Transpose(-1))
    );
    assert_eq!(ControlAction::Panic.request(&s), Some(Request::Panic));
    assert_eq!(ControlAction::TapTempo.request(&s), None);
}

#[test]
fn tempo_steps_clamp_through_the_transport() {
    let s = state();
    assert_eq!(
        ControlAction::TempoUp.request(&s),
        Some(Request::SetTempo(12_100))
    );
    assert_eq!(
        ControlAction::TempoDown.request(&s),
        Some(Request::SetTempo(11_900))
    );
    let low = ActionState { tempo: 0, ..s };
    assert_eq!(
        ControlAction::TempoDown.request(&low),
        Some(Request::SetTempo(0))
    );
}

#[test]
fn switch_triggers_once_per_press_with_hysteresis() {
    let mut sw = Switch::new();
    let presses: Vec<bool> = [0, 70, 60, 70, 50, 70]
        .into_iter()
        .map(|v| sw.update(v, 64, 8, 0, 0))
        .collect();
    assert_eq!(presses, vec![false, true, false, false, false, true]);
}

#[test]
fn cc_binding_matches_any_channel_when_none() {
    let any = ControlSource::Cc {
        channel: None,
        controller: 67,
    };
    let one = ControlSource::Cc {
        channel: Some(2),
        controller: 67,
    };
    let input = |channel| ControlInput::Cc {
        channel,
        controller: 67,
        value: 127,
    };
    assert!(any.matches(&input(0)));
    assert!(any.matches(&input(5)));
    assert!(one.matches(&input(2)));
    assert!(!one.matches(&input(3)));
    let note = ControlSource::Note {
        channel: None,
        key: 36,
    };
    assert!(note.matches(&ControlInput::Note {
        channel: 9,
        key: 36,
        on: true
    }));
    assert!(!any.matches(&ControlInput::Program {
        channel: 0,
        program: 67
    }));
}

#[test]
fn default_bindings_are_the_soft_and_sostenuto_pedals() {
    assert_eq!(
        default_bindings(),
        vec![
            Binding {
                source: ControlSource::Cc {
                    channel: None,
                    controller: 67
                },
                action: ControlAction::NextVariation,
            },
            Binding {
                source: ControlSource::Cc {
                    channel: None,
                    controller: 66
                },
                action: ControlAction::StartStop,
            },
        ]
    );
    let c = Config::default();
    assert_eq!(c.controls.bindings, default_bindings());
    let space = default_shortcuts()
        .into_iter()
        .find(|s| s.key == "Space")
        .map(|s| s.action);
    assert_eq!(space, Some(ControlAction::StartStop));
    assert_eq!(c.controls.shortcuts, default_shortcuts());
}

#[test]
fn controls_config_defaults_and_clamps() {
    let mut c = Config::default();
    assert_eq!(c.controls.switch_threshold, 64);
    assert_eq!(c.controls.switch_hysteresis, 8);
    assert_eq!(c.tuning.watchdog_ms, 500);
    assert_eq!(c.tuning.reconnect_interval_ms, 2000);
    assert_eq!(c.tuning.loader_threads, 1);
    assert_eq!(c.tuning.conductor_queue_capacity, 256);
    assert_eq!(c.ui.max_messages, 20);
    assert_eq!(c.sound.keyboard, [None, None, None, None]);
    c.controls.switch_threshold = 0;
    c.controls.switch_hysteresis = 100;
    c.tuning.watchdog_ms = 1;
    c.tuning.reconnect_interval_ms = 1;
    c.tuning.loader_threads = 0;
    c.tuning.conductor_queue_capacity = 1;
    c.ui.max_messages = 0;
    let w = c.validate();
    let fields: Vec<&str> = w.iter().map(|w| w.field).collect();
    for f in [
        "controls.switch_threshold",
        "controls.switch_hysteresis",
        "tuning.watchdog_ms",
        "tuning.reconnect_interval_ms",
        "tuning.loader_threads",
        "tuning.conductor_queue_capacity",
        "ui.max_messages",
    ] {
        assert!(fields.contains(&f), "{f} not clamped");
    }
    assert_eq!(c.controls.switch_threshold, 1);
    // Clamped to 32, then below the threshold of 1: off only at 0.
    assert_eq!(c.controls.switch_hysteresis, 0);
    // A keyboard sound choice survives a round trip.
    c.sound.keyboard[0] = Some(SoundChoice {
        source: "piano.sf2".into(),
        bank: 0,
        program: 0,
    });
    let json = serde_json::to_string(&c).unwrap_or_default();
    let back: Config = serde_json::from_str(&json).unwrap_or_default();
    assert_eq!(back.sound.keyboard, c.sound.keyboard);
}

#[test]
fn switch_ignores_contact_bounce() {
    let mut sw = Switch::new();
    // A 0/127 pedal that bounces on press and on release, 2 ms apart,
    // with a 40 ms debounce.
    let debounce = 40_000;
    let presses: Vec<bool> = [
        (127, 0),
        (0, 2_000),
        (127, 4_000),
        (0, 300_000),
        (127, 302_000),
        (0, 304_000),
        (127, 900_000),
    ]
    .into_iter()
    .map(|(v, t)| sw.update(v, 64, 8, t, debounce))
    .collect();
    assert_eq!(presses, vec![true, false, false, false, false, false, true]);
}

#[test]
fn a_quick_tap_after_a_release_still_counts() {
    let mut sw = Switch::new();
    let presses: Vec<bool> = [(127, 0), (0, 30_000), (127, 100_000)]
        .into_iter()
        .map(|(v, t)| sw.update(v, 64, 8, t, 40_000))
        .collect();
    assert_eq!(presses, vec![true, false, true]);
}

#[test]
fn open_library_has_a_default_key() {
    let shortcuts = fk_model::control::default_shortcuts();
    assert!(
        shortcuts
            .iter()
            .any(|s| s.key == "L" && s.action == fk_model::control::ControlAction::OpenLibrary)
    );
    let mut keys: Vec<&str> = shortcuts.iter().map(|s| s.key.as_str()).collect();
    keys.sort_unstable();
    let n = keys.len();
    keys.dedup();
    assert_eq!(keys.len(), n, "two default shortcuts share a key");
}

fn cc(n: u8) -> ControlSource {
    ControlSource::Cc {
        channel: None,
        controller: n,
    }
}

#[test]
fn bind_control_moves_a_control_between_actions() {
    let mut b = default_bindings();
    // CC 66 starts and stops; give it to Fill.
    assert_eq!(
        control_owner(&b, &cc(66), ControlAction::Fill),
        Some(ControlAction::StartStop)
    );
    bind_control(
        &mut b,
        Binding {
            source: cc(66),
            action: ControlAction::Fill,
        },
    );
    assert_eq!(b.iter().filter(|x| x.source == cc(66)).count(), 1);
    assert!(!b.iter().any(|x| x.action == ControlAction::StartStop));
    // A second control for Fill replaces the first.
    bind_control(
        &mut b,
        Binding {
            source: cc(80),
            action: ControlAction::Fill,
        },
    );
    assert_eq!(
        b.iter()
            .filter(|x| x.action == ControlAction::Fill)
            .map(|x| x.source)
            .collect::<Vec<_>>(),
        [cc(80)]
    );
}

#[test]
fn bind_key_keeps_one_key_per_action() {
    let mut s = default_shortcuts();
    assert_eq!(
        key_owner(&s, "F5", ControlAction::Break),
        Some(ControlAction::Fill)
    );
    bind_key(
        &mut s,
        Shortcut {
            key: "F5".to_owned(),
            action: ControlAction::Break,
        },
    );
    assert_eq!(s.iter().filter(|x| x.key == "F5").count(), 1);
    assert_eq!(
        s.iter()
            .filter(|x| x.action == ControlAction::Break)
            .count(),
        1
    );
    assert!(!s.iter().any(|x| x.action == ControlAction::Fill));
    assert!(!s.iter().any(|x| x.key == "F6"));
}

#[test]
fn owners_ignore_the_action_itself() {
    let b = default_bindings();
    assert_eq!(control_owner(&b, &cc(66), ControlAction::StartStop), None);
    assert_eq!(control_owner(&b, &cc(90), ControlAction::Fill), None);
    let s = default_shortcuts();
    assert_eq!(key_owner(&s, "F5", ControlAction::Fill), None);
    assert_eq!(key_owner(&s, "Q", ControlAction::Fill), None);
}

#[test]
fn defaults_per_action() {
    assert_eq!(
        default_key(ControlAction::StageMode).as_deref(),
        Some("F11")
    );
    assert_eq!(default_key(ControlAction::Fill).as_deref(), Some("F5"));
    assert_eq!(default_key(ControlAction::Accompaniment), None);
    assert_eq!(default_control(ControlAction::StartStop), Some(cc(66)));
    assert_eq!(default_control(ControlAction::Fill), None);
}

#[test]
fn rotary_speed_is_bound_to_r() {
    use fk_model::control::{ControlAction, default_key, shortcut_schema};
    assert_eq!(
        default_key(ControlAction::RotarySpeed).as_deref(),
        Some("R")
    );
    assert_eq!(shortcut_schema(ControlAction::RotarySpeed), 4);
    assert_eq!(fk_model::config::Config::SCHEMA_VERSION, 4);
}

#[test]
fn r59_drawbars_are_the_continuous_actions() {
    use fk_model::control::ControlAction;
    assert!(ControlAction::Drawbar(3).is_continuous());
    assert!(!ControlAction::StartStop.is_continuous());
}

#[test]
fn volume_actions_are_continuous() {
    use fk_model::control::ControlAction as A;
    for a in [A::PartVolume(0), A::StyleVolume(3), A::SongVolume(15)] {
        assert!(a.is_continuous(), "{a:?}");
    }
    assert!(!A::ToggleMute(3).is_continuous());
}

#[test]
fn fill_to_maps_to_its_request_and_auto_fill_to_none() {
    use fk_model::control::ControlAction as A;
    assert_eq!(
        A::FillTo(Variation::B).request(&state()),
        Some(Request::FillTo(Variation::B))
    );
    assert_eq!(A::AutoFill.request(&state()), None);
}

#[test]
fn the_loop_keys_are_no_transport_requests_and_restart_is() {
    use fk_model::control::ControlAction as A;
    assert_eq!(A::ChordRecord.request(&state()), None);
    assert_eq!(A::ChordLoop.request(&state()), None);
    assert_eq!(
        A::RestartSection.request(&state()),
        Some(Request::RestartSection)
    );
}
