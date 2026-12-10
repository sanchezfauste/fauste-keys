use fk_plugins::clap::{Instance, scan_file};
use fk_plugins::link::RawEvent;
use fk_plugins::testing::build_test_artifacts;

const RATE: f64 = 48_000.0;

fn rising_crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

#[test]
fn scan_finds_the_test_sine() {
    let a = build_test_artifacts();
    let found = scan_file(&a.plugin).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "fauste-keys.test-sine");
    assert_eq!(found[0].name, "Test Sine");
    assert!(found[0].instrument);
}

#[test]
fn a_note_renders_its_pitch() {
    let a = build_test_artifacts();
    let mut p = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 512).unwrap();
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let on = RawEvent {
        frame: 0,
        bytes: [0x90, 69, 127],
        len: 3,
    };
    for block in 0..94 {
        let (mut bl, mut br) = (vec![0.0; 512], vec![0.0; 512]);
        let events: &[RawEvent] = if block == 0 { &[on] } else { &[] };
        p.process(512, events, &mut bl, &mut br);
        l.extend(bl);
        r.extend(br);
    }
    // About one second: 440 rising zero crossings.
    let n = rising_crossings(&l[..48_000]);
    assert!((438..=442).contains(&n), "{n}");
    assert_eq!(l, r);
    let peak = l.iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!((0.45..=0.51).contains(&peak), "{peak}");
    // A note-off silences it.
    let off = RawEvent {
        frame: 0,
        bytes: [0x80, 69, 0],
        len: 3,
    };
    let (mut bl, mut br) = (vec![1.0; 512], vec![1.0; 512]);
    p.process(512, &[off], &mut bl, &mut br);
    assert!(bl.iter().all(|x| *x == 0.0));
}

#[test]
fn state_round_trips() {
    let a = build_test_artifacts();
    let mut p = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 64).unwrap();
    let saved = p.save_state().unwrap();
    assert_eq!(saved, vec![0]);
    assert!(p.load_state(&[3]));
    assert_eq!(p.save_state().unwrap(), vec![3]);
    assert!(!p.load_state(&[]));
}

#[test]
fn a_file_that_is_not_a_plugin_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fake.clap");
    std::fs::write(&path, b"not a library").unwrap();
    assert!(scan_file(&path).is_err());
    assert!(Instance::load(&path, "x", RATE, 64).is_err());
    assert!(scan_file(&dir.path().join("missing.clap")).is_err());
}

#[test]
fn an_unknown_id_is_an_error() {
    let a = build_test_artifacts();
    assert!(Instance::load(&a.plugin, "no.such.plugin", RATE, 64).is_err());
}

#[test]
fn a_plugin_that_does_not_activate_is_an_error_and_never_deactivated() {
    let a = build_test_artifacts();
    // The strict variant aborts this process if it is deactivated or
    // stopped without having started.
    let r = Instance::load(&a.plugin, "fauste-keys.test-sine-strict", RATE, 64);
    assert!(r.is_err());
}
