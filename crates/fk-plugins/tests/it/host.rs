use std::path::PathBuf;
use std::time::{Duration, Instant};

use fk_plugins::client::{self, HostProcess, HostStatus, PluginEntry, WindowNews};
use fk_plugins::link::{Link, RawEvent};
use fk_plugins::testing::build_test_artifacts;

const ID: &str = "fauste-keys.test-sine";

struct Running {
    _dir: tempfile::TempDir,
    link: Link,
    host: HostProcess,
}

fn start() -> Running {
    start_id(ID)
}

fn start_id(id: &str) -> Running {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let link = Link::create(&path, 256, 64).unwrap();
    let mut host = HostProcess::spawn(&a.host, &path, &a.plugin, id, 48_000.0, 256).unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while host.poll() == HostStatus::Starting {
        assert!(Instant::now() < until, "the helper never got ready");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(host.poll(), HostStatus::Ready);
    Running {
        _dir: dir,
        link,
        host,
    }
}

fn block(link: &Link, events: &[RawEvent], within: Duration) -> Option<Vec<f32>> {
    link.begin();
    for e in events {
        assert!(link.push_event(*e));
    }
    let seq = link.request(256);
    if !link.wait(seq, Instant::now() + within) {
        return None;
    }
    let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
    link.read_audio(&mut l, &mut r);
    Some(l)
}

fn on(key: u8) -> RawEvent {
    RawEvent {
        frame: 0,
        bytes: [0x90, key, 100],
        len: 3,
    }
}

fn wait_status(host: &mut HostProcess, want: HostStatus) {
    let until = Instant::now() + Duration::from_secs(5);
    while host.poll() != want {
        assert!(Instant::now() < until, "status {:?}", host.poll());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn scan_through_the_helper() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("deep").join("er");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::copy(&a.plugin, sub.join("sine.clap")).unwrap();
    std::fs::write(dir.path().join("broken.clap"), b"not a library").unwrap();
    std::fs::write(dir.path().join("notes.txt"), b"ignored").unwrap();
    let found = client::scan(
        &a.host,
        &[dir.path().to_path_buf()],
        Duration::from_secs(20),
        10_000,
    );
    assert_eq!(
        found,
        vec![PluginEntry {
            id: ID.into(),
            name: "Test Sine".into(),
            vendor: "Fauste Keys tests".into(),
            path: sub.join("sine.clap").to_string_lossy().into_owned(),
        }]
    );
    let none = client::scan(
        &a.host,
        &[PathBuf::from("/no/such/folder")],
        Duration::from_secs(5),
        10_000,
    );
    assert!(none.is_empty());
}

#[test]
fn run_renders_through_the_link() {
    let mut r = start();
    let first = block(&r.link, &[on(69)], Duration::from_secs(2)).unwrap();
    assert!(first.iter().any(|x| x.abs() > 0.1));
    for _ in 0..50 {
        let l = block(&r.link, &[], Duration::from_secs(2)).unwrap();
        assert!(l.iter().any(|x| x.abs() > 0.1));
    }
    assert_eq!(r.host.poll(), HostStatus::Ready);
}

#[test]
fn a_slow_block_misses_its_deadline_and_the_next_one_plays() {
    let r = start();
    // Key 1 makes the plugin sleep 50 ms.
    assert!(block(&r.link, &[on(1)], Duration::from_millis(5)).is_none());
    assert!(!r.link.is_idle());
    let until = Instant::now() + Duration::from_secs(2);
    while !r.link.is_idle() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    }
    let l = block(&r.link, &[on(69)], Duration::from_secs(2)).unwrap();
    assert!(l.iter().any(|x| x.abs() > 0.1));
}

#[test]
fn a_crash_is_seen_as_exited() {
    let mut r = start();
    // Key 2 aborts the plugin's process.
    assert!(block(&r.link, &[on(2)], Duration::from_millis(200)).is_none());
    wait_status(&mut r.host, HostStatus::Exited);
}

#[test]
fn the_helper_exits_when_stdin_closes() {
    let mut r = start();
    r.host.close_input();
    wait_status(&mut r.host, HostStatus::Exited);
}

#[test]
fn the_helper_exits_when_the_link_stops() {
    let mut r = start();
    r.link.stop();
    wait_status(&mut r.host, HostStatus::Exited);
}

#[test]
fn state_through_the_helper() {
    let mut r = start();
    assert_eq!(r.host.request_state(Duration::from_secs(2)), Some(vec![0]));
    assert!(r.host.load_state(&[3], Duration::from_secs(2)));
    assert_eq!(r.host.request_state(Duration::from_secs(2)), Some(vec![3]));
    assert!(!r.host.load_state(&[], Duration::from_secs(2)));
    // It still plays.
    assert!(block(&r.link, &[on(69)], Duration::from_secs(2)).is_some());
}

#[test]
fn a_missing_plugin_fails_to_start() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let _link = Link::create(&path, 256, 64).unwrap();
    let mut host =
        HostProcess::spawn(&a.host, &path, &a.plugin, "no.such.id", 48_000.0, 256).unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        match host.poll() {
            HostStatus::Failed(why) => {
                assert!(why.contains("no.such.id"), "{why}");
                break;
            }
            HostStatus::Starting => {}
            other => panic!("{other:?}"),
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_hung_plugin_still_ends_when_stdin_closes() {
    let mut r = start();
    // Key 3 hangs the plugin inside its process call.
    assert!(block(&r.link, &[on(3)], Duration::from_millis(100)).is_none());
    r.host.close_input();
    wait_status(&mut r.host, HostStatus::Exited);
}

#[test]
fn a_scan_stops_at_its_file_limit() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..5 {
        std::fs::write(dir.path().join(format!("p{i}.clap")), b"x").unwrap();
    }
    let found = client::find_plugin_files(&[dir.path().to_path_buf()], 3);
    assert_eq!(found.len(), 3);
}

fn window_news(host: &mut HostProcess, until: WindowNews) -> Vec<WindowNews> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut news = Vec::new();
    while !news.contains(&until) {
        assert!(Instant::now() < deadline, "{news:?}");
        host.poll();
        news.extend(host.take_window_news());
        std::thread::sleep(Duration::from_millis(5));
    }
    news
}

#[test]
fn a_window_shows_closes_and_keeps_its_change() {
    let mut r = start();
    assert!(r.host.show_window());
    // Test Sine's window changes its state and closes by itself.
    let news = window_news(&mut r.host, WindowNews::Closed);
    assert_eq!(news, vec![WindowNews::Shown, WindowNews::Closed]);
    assert_eq!(r.host.request_state(Duration::from_secs(2)), Some(vec![42]));
}

#[test]
fn hide_closes_the_window() {
    let mut r = start();
    assert!(r.host.show_window());
    window_news(&mut r.host, WindowNews::Shown);
    assert!(r.host.hide_window());
    window_news(&mut r.host, WindowNews::Closed);
    // Closed before its timer changed anything.
    assert_eq!(r.host.request_state(Duration::from_secs(2)), Some(vec![0]));
}

#[test]
fn no_window_is_a_failure() {
    let mut r = start_id("fauste-keys.test-sine-plain");
    assert!(r.host.show_window());
    let news = window_news(
        &mut r.host,
        WindowNews::Failed("the plugin has no window".into()),
    );
    assert_eq!(news.len(), 1);
}

#[test]
fn a_state_answer_while_blocks_run() {
    let r = start();
    let Running { link, mut host, .. } = r;
    std::thread::scope(|s| {
        let blocks = s.spawn(|| {
            (0..200)
                .filter(|_| block(&link, &[], Duration::from_millis(100)).is_some())
                .count()
        });
        for _ in 0..20 {
            assert_eq!(host.request_state(Duration::from_secs(2)), Some(vec![0]));
        }
        assert_eq!(blocks.join().unwrap(), 200);
    });
}

/// A block at a time, paced as a sound card would (one every 5 ms): the
/// helper answers well within a block even after idling between them.
#[test]
fn the_helper_answers_paced_blocks_quickly() {
    let r = start();
    let mut times = Vec::new();
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        r.link.begin();
        let at = Instant::now();
        let seq = r.link.request(256);
        let done = r.link.wait(seq, at + Duration::from_millis(100));
        times.push(at.elapsed());
        assert!(done, "a block took over 100 ms");
    }
    times.sort();
    let p50 = times[100];
    let p90 = times[180];
    let max = times[199];
    assert!(
        p90 < Duration::from_millis(2),
        "round trips: p50 {p50:?}, p90 {p90:?}, max {max:?}"
    );
}

/// As a sound card drives a plugin: 1024-frame blocks one block's time
/// apart, each waited for up to half its duration, a held note.
#[test]
fn paced_blocks_keep_up_and_sound() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let link = Link::create(&path, 1024, 64).unwrap();
    let mut host = HostProcess::spawn(&a.host, &path, &a.plugin, ID, 48_000.0, 1024).unwrap();
    wait_status(&mut host, HostStatus::Ready);
    let deadline = Duration::from_micros(10_667);
    let (mut misses, mut run, mut worst_run, mut skipped) = (0, 0, 0, 0);
    let mut peak = 0f32;
    let mut times = Vec::new();
    let mut note = Some(on(69));
    let period = Duration::from_micros(21_333);
    let mut next = Instant::now();
    for _ in 0..100 {
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
        next = Instant::now() + period;
        if !link.is_idle() {
            skipped += 1;
            run += 1;
            worst_run = worst_run.max(run);
            continue;
        }
        link.begin();
        if let Some(e) = note.take() {
            assert!(link.push_event(e));
        }
        let at = Instant::now();
        let seq = link.request(1024);
        let done = link.wait(seq, at + deadline);
        times.push(at.elapsed());
        if done {
            run = 0;
            let (mut l, mut r) = (vec![0.0; 1024], vec![0.0; 1024]);
            link.read_audio(&mut l, &mut r);
            peak = l.iter().fold(peak, |m, x| m.max(x.abs()));
        } else {
            misses += 1;
            run += 1;
            worst_run = worst_run.max(run);
        }
    }
    times.sort();
    let stats = format!(
        "misses {misses}, skipped {skipped}, worst run {worst_run}, peak {peak}, \
         p50 {:?}, p90 {:?}, max {:?}",
        times[times.len() / 2],
        times[times.len() * 9 / 10],
        times[times.len() - 1]
    );
    assert!(worst_run < 8 && peak > 0.3, "{stats}");
}

/// Test Sine's VST3 class, as the VST3 tests name it.
const VST3_ID: &str = "46414B455445535453494E4556535433";

fn start_vst3() -> (Running, PathBuf) {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let bundle = fk_plugins::testing::vst3_bundle(&a, dir.path());
    let path = dir.path().join("link");
    let link = Link::create(&path, 256, 64).unwrap();
    let mut host = HostProcess::spawn(&a.host, &path, &bundle, VST3_ID, 48_000.0, 256).unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while host.poll() == HostStatus::Starting {
        assert!(Instant::now() < until, "the helper never got ready");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(host.poll(), HostStatus::Ready);
    (
        Running {
            _dir: dir,
            link,
            host,
        },
        bundle,
    )
}

#[test]
fn vst3_scan_through_the_helper_finds_bundles() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("deep");
    std::fs::create_dir_all(&sub).unwrap();
    let bundle = fk_plugins::testing::vst3_bundle(&a, &sub);
    std::fs::create_dir_all(dir.path().join("broken.vst3").join("Contents")).unwrap();
    let found = client::scan(
        &a.host,
        &[dir.path().to_path_buf()],
        Duration::from_secs(20),
        10_000,
    );
    assert_eq!(
        found,
        vec![PluginEntry {
            id: VST3_ID.into(),
            name: "Test Sine".into(),
            vendor: "Fauste Keys tests".into(),
            path: bundle.to_string_lossy().into_owned(),
        }]
    );
}

#[test]
fn vst3_runs_through_the_link() {
    let (mut r, _) = start_vst3();
    let first = block(&r.link, &[on(69)], Duration::from_secs(2)).unwrap();
    assert!(first.iter().any(|x| x.abs() > 0.1));
    for _ in 0..20 {
        let l = block(&r.link, &[], Duration::from_secs(2)).unwrap();
        assert!(l.iter().any(|x| x.abs() > 0.1));
    }
    assert_eq!(r.host.poll(), HostStatus::Ready);
}

#[test]
fn vst3_a_crash_is_seen_as_exited() {
    let (mut r, _) = start_vst3();
    assert!(block(&r.link, &[on(2)], Duration::from_millis(200)).is_none());
    wait_status(&mut r.host, HostStatus::Exited);
}

#[test]
fn vst3_state_through_the_helper() {
    let (mut r, _) = start_vst3();
    let saved = r.host.request_state(Duration::from_secs(2)).unwrap();
    assert!(saved.starts_with(b"FKV3"));
    assert!(r.host.load_state(&saved, Duration::from_secs(2)));
    assert!(!r.host.load_state(&[3], Duration::from_secs(2)));
}
