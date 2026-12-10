use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use fk_plugins::link::{Link, RawEvent};

fn pair(max_block: u32, max_events: u32) -> (tempfile::TempDir, Link, Link) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let app = Link::create(&path, max_block, max_events).unwrap();
    let host = Link::open(&path).unwrap();
    (dir, app, host)
}

#[test]
fn a_round_trip_between_two_mappings() {
    let (_dir, app, host) = pair(64, 16);
    let stop = Arc::new(AtomicBool::new(false));
    let host_stop = Arc::clone(&stop);
    let t = std::thread::spawn(move || {
        let mut events = Vec::new();
        while let Some((seq, frames)) = host.next_request(&host_stop) {
            host.events(&mut events);
            // Each frame: the sum of the events' velocities; right = frame.
            let v: f32 = events.iter().map(|e| f32::from(e.bytes[2])).sum();
            let l: Vec<f32> = (0..frames).map(|_| v).collect();
            let r: Vec<f32> = (0..frames).map(|f| f as f32).collect();
            host.write_audio(&l, &r);
            host.complete(seq);
        }
    });
    for block in 0..20u8 {
        assert!(app.is_idle());
        app.begin();
        assert!(app.push_event(RawEvent {
            frame: 0,
            bytes: [0x90, 60, block],
            len: 3
        }));
        assert!(app.push_event(RawEvent {
            frame: 3,
            bytes: [0x90, 64, 1],
            len: 3
        }));
        let seq = app.request(32);
        assert!(app.wait(seq, Instant::now() + Duration::from_secs(2)));
        let (mut l, mut r) = (vec![0.0; 32], vec![0.0; 32]);
        app.read_audio(&mut l, &mut r);
        assert!(l.iter().all(|x| *x == f32::from(block) + 1.0), "{l:?}");
        assert_eq!(r[31], 31.0);
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    t.join().unwrap();
}

#[test]
fn wait_times_out_without_a_host() {
    let (_dir, app, _host) = pair(64, 16);
    app.begin();
    let seq = app.request(64);
    let start = Instant::now();
    assert!(!app.wait(seq, start + Duration::from_millis(5)));
    assert!(start.elapsed() < Duration::from_millis(100));
    assert!(!app.is_idle());
}

#[test]
fn events_past_capacity_are_refused() {
    let (_dir, app, host) = pair(64, 4);
    app.begin();
    let e = RawEvent {
        frame: 0,
        bytes: [0x90, 1, 1],
        len: 3,
    };
    for _ in 0..4 {
        assert!(app.push_event(e));
    }
    assert!(!app.push_event(e));
    app.request(1);
    let mut got = Vec::new();
    host.events(&mut got);
    assert_eq!(got.len(), 4);
    assert_eq!(got[0], e);
}

#[test]
fn audio_past_the_block_is_clamped() {
    let (_dir, app, host) = pair(8, 4);
    app.begin();
    let seq = app.request(1000);
    host.write_audio(&[1.0; 100], &[2.0; 100]);
    host.complete(seq);
    let (mut l, mut r) = (vec![0.0; 100], vec![0.0; 100]);
    app.read_audio(&mut l, &mut r);
    assert_eq!(&l[..8], &[1.0; 8]);
    assert_eq!(&r[..8], &[2.0; 8]);
    assert!(l[8..].iter().all(|x| *x == 0.0));
}

#[test]
fn open_rejects_a_foreign_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other");
    std::fs::write(&path, vec![7u8; 4096]).unwrap();
    assert!(Link::open(&path).is_err());
    std::fs::write(&path, b"").unwrap();
    assert!(Link::open(&path).is_err());
    assert!(Link::open(&dir.path().join("missing")).is_err());
}

#[test]
fn stop_ends_the_host_wait() {
    let (_dir, app, host) = pair(8, 4);
    let stop = AtomicBool::new(false);
    app.stop();
    assert!(host.next_request(&stop).is_none());
}

#[test]
fn create_refuses_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    std::fs::write(&path, b"someone else's").unwrap();
    assert!(Link::create(&path, 64, 4).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"someone else's");
}

#[test]
fn link_folders_are_new_and_private() {
    use fk_plugins::link::private_dir;
    let parent = tempfile::tempdir().unwrap();
    let a = private_dir(parent.path()).unwrap();
    let b = private_dir(parent.path()).unwrap();
    assert_ne!(a, b);
    assert!(a.starts_with(parent.path()) && a.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&a).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}

#[test]
fn the_wake_up_goes_with_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let link = Link::create(&path, 64, 4).unwrap();
    drop(link);
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    // The link file stays (the engine removes it); nothing else does.
    assert_eq!(left.len(), 1, "{left:?}");
}
