use fk_model::config::Config;
use fk_model::insert::{InsertKind, InsertSettings, param_count};
use fk_model::registration::Registration;

#[test]
fn defaults_per_kind() {
    let d = |k| InsertSettings::for_kind(k);
    assert_eq!(d(InsertKind::None), InsertSettings::default());
    assert_eq!(d(InsertKind::None).kind, InsertKind::None);
    assert_eq!(d(InsertKind::Rotary).params[..3], [0.2, 0.5, 0.7]);
    assert_eq!(d(InsertKind::Rotary).mix, 1.0);
    assert_eq!(d(InsertKind::Amp).params, [0.5, 0.5, 0.5, 0.7]);
    assert_eq!(d(InsertKind::Amp).mix, 1.0);
    assert_eq!(d(InsertKind::Delay).params, [0.15, 0.35, 0.0, 0.7]);
    assert_eq!(d(InsertKind::Delay).mix, 0.3);
    assert_eq!(d(InsertKind::Distortion).params, [0.6, 0.5, 0.6, 0.0]);
    assert_eq!(d(InsertKind::Distortion).mix, 1.0);
    assert_eq!(d(InsertKind::Phaser).params, [0.2, 0.7, 0.4, 0.0]);
    assert_eq!(d(InsertKind::Phaser).mix, 0.5);
    assert_eq!(d(InsertKind::Delay).kind, InsertKind::Delay);
    assert_eq!(param_count(InsertKind::None), 0);
    assert_eq!(param_count(InsertKind::Rotary), 3);
    assert_eq!(param_count(InsertKind::Amp), 4);
}

#[test]
fn sanitize_clamps_and_repairs() {
    let mut s = InsertSettings {
        kind: InsertKind::Delay,
        params: [2.0, -1.0, f32::NAN, 0.5],
        mix: f32::INFINITY,
    };
    s.sanitize();
    assert_eq!(s.params, [1.0, 0.0, 0.0, 0.5]);
    assert_eq!(s.mix, 0.3, "a mix that is not finite takes the default");
}

#[test]
fn config_inserts_default_none_and_are_sanitized() {
    let mut c = Config::default();
    assert!(c.sound.inserts.iter().all(|i| i.kind == InsertKind::None));
    c.sound.inserts[1].params[0] = 9.0;
    let w = c.validate();
    assert_eq!(c.sound.inserts[1].params[0], 1.0);
    assert!(w.iter().any(|x| x.field == "sound.inserts"));
    let json = serde_json::to_string(&c).unwrap();
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sound.inserts, c.sound.inserts);
}

#[test]
fn old_registration_has_no_insert() {
    let mut r: Registration =
        serde_json::from_str(r#"{"name": "Old", "parts": [{"volume": 90}, {}, {}, {}]}"#).unwrap();
    assert!(
        r.parts
            .iter()
            .all(|p| p.insert == InsertSettings::default())
    );
    r.parts[0].insert.mix = -3.0;
    r.sanitize();
    assert_eq!(r.parts[0].insert.mix, 0.0);
}
