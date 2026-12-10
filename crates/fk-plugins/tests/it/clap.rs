use std::time::{Duration, Instant};

use fk_plugins::clap::{Instance, WindowKind, WindowNews, scan_file};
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
fn process_runs_off_the_main_thread() {
    // Test Sine aborts when `process` runs on the thread that loaded it.
    let a = build_test_artifacts();
    let inst = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 512).unwrap();
    let (mut l, mut r) = (Vec::new(), Vec::new());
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
                l.extend(bl);
                r.extend(br);
            }
            // A note-off silences it.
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
    // About one second: 440 rising zero crossings.
    let n = rising_crossings(&l[..48_000]);
    assert!((438..=442).contains(&n), "{n}");
    assert_eq!(l, r);
    let peak = l.iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!((0.45..=0.51).contains(&peak), "{peak}");
}

#[test]
fn a_floating_window_ticks_and_closes() {
    let a = build_test_artifacts();
    let inst = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 64).unwrap();
    assert_eq!(inst.name(), "Test Sine");
    assert_eq!(inst.create_window(1.0).unwrap(), WindowKind::Floating);
    // Its timer changes the state and closes the window by itself.
    let until = Instant::now() + Duration::from_secs(2);
    let mut news = Vec::new();
    while !news.contains(&WindowNews::Closed) && Instant::now() < until {
        inst.tick(Duration::from_millis(5));
        news.extend(inst.take_window_news());
    }
    assert!(news.contains(&WindowNews::Closed), "{news:?}");
    assert_eq!(inst.save_state().unwrap(), vec![42]);
    inst.close_window();
}

#[test]
fn a_plugin_without_a_window_is_an_error() {
    let a = build_test_artifacts();
    // The strict variant has no window; it is loaded without activating.
    assert!(Instance::load(&a.plugin, "fauste-keys.test-sine-strict", RATE, 64).is_err());
    let inst = Instance::load(&a.plugin, "fauste-keys.test-sine-plain", RATE, 64).unwrap();
    assert!(inst.create_window(1.0).is_err());
}

#[test]
fn state_round_trips() {
    let a = build_test_artifacts();
    let p = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 64).unwrap();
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

#[test]
fn one_processor_at_a_time() {
    let a = build_test_artifacts();
    let inst = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 64).unwrap();
    let first = inst.processor();
    assert!(first.is_some());
    assert!(inst.processor().is_none());
    drop(first);
    assert!(inst.processor().is_some());
}

#[test]
fn main_thread_calls_from_another_thread_do_nothing() {
    let a = build_test_artifacts();
    let inst = Instance::load(&a.plugin, "fauste-keys.test-sine", RATE, 64).unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            assert_eq!(inst.save_state(), None);
            assert!(!inst.load_state(&[3]));
            assert!(inst.create_window(1.0).is_err());
        });
    });
    assert_eq!(inst.save_state(), Some(vec![0]));
}
