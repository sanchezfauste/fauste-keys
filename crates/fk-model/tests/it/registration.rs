use fk_model::control::{ActionState, ControlAction};
use fk_model::registration::{FreezeGroup, Registration};
use fk_model::transport::{TEMPO_MAX, TEMPO_MIN};

#[test]
fn defaults_and_round_trip() {
    let r = Registration::default();
    assert_eq!(r.tempo, 12_000);
    assert!(
        r.parts
            .iter()
            .all(|p| p.on && p.volume == 100 && p.octave == 0)
    );
    let text = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<Registration>(&text).unwrap(), r);
    assert_eq!(serde_json::from_str::<Registration>("{}").unwrap(), r);
}

#[test]
fn sanitize_clamps() {
    let mut r = Registration {
        tempo: 1,
        transpose: 40,
        eq_low_db: f32::NAN,
        eq_high_db: 30.0,
        split_point: 200,
        ..Registration::default()
    };
    r.parts[0].octave = -9;
    r.parts[1].volume = 200;
    r.sanitize();
    assert_eq!(r.tempo, TEMPO_MIN);
    assert_eq!(r.transpose, 12);
    assert_eq!(r.parts[0].octave, -2);
    assert_eq!(r.parts[1].volume, 127);
    assert_eq!(r.eq_low_db, 0.0);
    assert_eq!(r.eq_high_db, 12.0);
    assert_eq!(r.split_point, 127);
    let mut fast = Registration {
        tempo: u32::MAX,
        ..Registration::default()
    };
    fast.sanitize();
    assert_eq!(fast.tempo, TEMPO_MAX);
}

#[test]
fn registration_settings_are_validated() {
    let d = fk_model::config::Config::default();
    assert_eq!(d.registration.slots_per_bank, 8);
    assert!(d.registration.freeze.is_empty());
    let mut c = d.clone();
    c.registration.slots_per_bank = 0;
    c.registration.freeze = vec![FreezeGroup::Style, FreezeGroup::Effects, FreezeGroup::Style];
    let w = c.validate();
    assert_eq!(c.registration.slots_per_bank, 1);
    assert_eq!(
        c.registration.freeze,
        [FreezeGroup::Style, FreezeGroup::Effects]
    );
    assert!(w.iter().any(|w| w.field == "registration.slots_per_bank"));
    assert!(w.iter().any(|w| w.field == "registration.freeze"));
    c.registration.slots_per_bank = 40;
    c.validate();
    assert_eq!(c.registration.slots_per_bank, 16);
}

#[test]
fn registration_actions_make_no_request() {
    let s = ActionState {
        tempo: 12_000,
        accompaniment: true,
        sync_start: false,
        sync_stop: false,
    };
    for a in [
        ControlAction::Registration(0),
        ControlAction::NextBank,
        ControlAction::PreviousBank,
        ControlAction::StoreMode,
    ] {
        assert_eq!(a.request(&s), None);
    }
    let keys = fk_model::control::default_shortcuts();
    let key = |a| keys.iter().find(|s| s.action == a).map(|s| s.key.as_str());
    assert_eq!(key(ControlAction::Registration(0)), Some("1"));
    assert_eq!(key(ControlAction::Registration(7)), Some("8"));
    assert_eq!(key(ControlAction::NextBank), Some("PageDown"));
    assert_eq!(key(ControlAction::StoreMode), Some("S"));
}

#[test]
fn old_registration_has_no_song() {
    let r: Registration = serde_json::from_str(r#"{"name": "Old"}"#).unwrap();
    assert_eq!(r.song, None);
    assert_eq!(r.song_tempo_ratio, 100);
    assert_eq!((r.song_mutes, r.song_solos), (0, 0));
    let mut odd = Registration {
        song_tempo_ratio: 1000,
        ..Registration::default()
    };
    odd.sanitize();
    assert_eq!(odd.song_tempo_ratio, 400);
}

#[test]
fn old_registration_has_no_plugin() {
    use fk_model::control::PluginSound;
    let r: Registration = serde_json::from_str(r#"{"name": "Old"}"#).unwrap();
    assert!(r.parts.iter().all(|p| p.plugin.is_none()));
    let mut r = Registration::default();
    r.parts[0].plugin = Some(PluginSound {
        id: "x.sine".into(),
        path: "/p/sine.clap".into(),
        name: "Sine".into(),
        state: Some("AAE=".into()),
    });
    let back: Registration = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(back, r);
}
