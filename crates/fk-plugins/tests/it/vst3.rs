//! VST3 instruments (Phase 7 design §7.1, R51–R54), with Test Sine's VST3
//! entry laid out as a bundle.

use fk_plugins::link::RawEvent;
use fk_plugins::testing::{build_test_artifacts, vst3_bundle};
use fk_plugins::vst3::{Instance, scan_file};

const RATE: f64 = 48_000.0;
/// Test Sine's VST3 class id.
const ID: &str = "46414B455445535453494E4556535433";

fn rising_crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

#[test]
fn r51_scan_finds_the_instrument_in_a_bundle() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let bundle = vst3_bundle(&a, dir.path());
    let found = scan_file(&bundle).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, ID);
    assert_eq!(found[0].name, "Test Sine");
    assert_eq!(found[0].vendor, "Fauste Keys tests");
    assert!(found[0].instrument);
}

#[test]
fn r51_a_folder_that_is_no_bundle_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fake.vst3");
    std::fs::create_dir_all(fake.join("Contents")).unwrap();
    assert!(scan_file(&fake).is_err());
    assert!(scan_file(&dir.path().join("missing.vst3")).is_err());
}

#[test]
fn r52_a_note_plays_a_sine_off_the_main_thread() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let bundle = vst3_bundle(&a, dir.path());
    let inst = Instance::load(&bundle, ID, RATE, 512).unwrap();
    assert_eq!(inst.name(), "Test Sine");
    let mut l = Vec::new();
    let on = RawEvent {
        frame: 0,
        bytes: [0x90, 69, 127],
        len: 3,
    };
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut p = inst.processor().unwrap();
            for block in 0..94 {
                let (mut bl, mut br) = (vec![0.0; 512], vec![0.0; 512]);
                let events: &[RawEvent] = if block == 0 { &[on] } else { &[] };
                p.process(512, events, &mut bl, &mut br);
                assert_eq!(bl, br);
                l.extend(bl);
            }
            let off = RawEvent {
                frame: 0,
                bytes: [0x80, 69, 0],
                len: 3,
            };
            let (mut bl, mut br) = (vec![1.0; 512], vec![1.0; 512]);
            p.process(512, &[off], &mut bl, &mut br);
            assert!(bl.iter().all(|x| *x == 0.0));
        });
    });
    let n = rising_crossings(&l[..48_000]);
    assert!((438..=442).contains(&n), "{n}");
    let peak = l.iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!((0.45..=0.51).contains(&peak), "{peak}");
}

#[test]
fn r53_state_round_trips() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let bundle = vst3_bundle(&a, dir.path());
    let p = Instance::load(&bundle, ID, RATE, 64).unwrap();
    let saved = p.save_state().unwrap();
    assert!(p.load_state(&saved));
    let q = Instance::load(&bundle, ID, RATE, 64).unwrap();
    // A state saved by another instance after a change comes back.
    assert!(q.load_state(&saved));
    assert_eq!(q.save_state().unwrap(), saved);
    assert!(!p.load_state(b"not a state"));
}

#[test]
fn r54_a_plugin_without_a_view_is_an_error() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let bundle = vst3_bundle(&a, dir.path());
    let inst = Instance::load(&bundle, ID, RATE, 64).unwrap();
    assert!(!inst.can_embed());
    assert!(inst.create_window(1.0).is_err());
    assert!(!inst.window_open());
}

#[test]
fn r52_an_unknown_class_is_an_error() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let bundle = vst3_bundle(&a, dir.path());
    assert!(Instance::load(&bundle, "00000000000000000000000000000000", RATE, 64).is_err());
    assert!(Instance::load(&bundle, "zz", RATE, 64).is_err());
}
