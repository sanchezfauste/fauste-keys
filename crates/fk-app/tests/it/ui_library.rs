#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;
use std::sync::Arc;

use egui::Key;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use fk_app::session::ServiceRequest;
use fk_engine::conductor::Command;
use fk_library::{FileKind, LibraryRequest, LibraryView, SongHit, StyleHit};
use fk_model::control::ControlAction;

use crate::fake::{FakeController, harness};

type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;

fn hit(name: &str, song: Option<(&str, f32)>) -> StyleHit {
    StyleHit {
        path: PathBuf::from(format!("/styles/{name}.sty")),
        name: name.to_owned(),
        folder: "Jazz".to_owned(),
        tempo_bpm: Some(120.0),
        time_signature: Some((4, 4)),
        ok: true,
        error: None,
        song: song.map(|(title, tempo)| SongHit {
            title: title.to_owned(),
            genre: "Swing".to_owned(),
            tempo_bpm: Some(tempo),
        }),
        ..StyleHit::default()
    }
}

fn with_folders(fake: &FakeController) {
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.library.folders = vec!["/styles".to_owned()];
        s.config = Arc::new(c);
    });
}

fn searches(fake: &FakeController) -> Vec<(u64, String)> {
    fake.library_requests
        .lock()
        .unwrap()
        .iter()
        .filter_map(|r| match r {
            LibraryRequest::Search { seq, query } => Some((*seq, query.text.clone())),
            _ => None,
        })
        .collect()
}

/// Answers the newest search with `rows`.
fn answer(fake: &FakeController, rows: Vec<StyleHit>) {
    let seq = searches(fake).last().map_or(0, |s| s.0);
    answer_as(fake, seq, rows);
}

fn answer_as(fake: &FakeController, seq: u64, rows: Vec<StyleHit>) {
    let mut v = LibraryView::clone(&fake.library_view.load());
    v.count = rows.len();
    v.folders = vec!["Jazz".to_owned()];
    v.results = rows.into();
    v.results_seq = seq;
    fake.library_view.store(Arc::new(v));
}

fn open(h: &mut H) {
    h.get_by_label_contains("Style:").click();
    h.run_steps(2);
}

fn browser_open(h: &H) -> bool {
    h.query_by_role_and_label(Role::TextInput, "Search styles")
        .is_some()
}

#[test]
fn style_button_opens_the_browser() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    assert!(browser_open(&h));
    assert!(
        fake.requests().is_empty(),
        "no dialog: {:?}",
        fake.requests()
    );
    h.get_by_label("Open file…").click();
    h.run_steps(2);
    assert_eq!(fake.requests(), vec![ServiceRequest::OpenStyle]);
}

#[test]
fn typing_sends_a_search_with_a_new_seq() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    let first = searches(&fake);
    assert_eq!(first.last().map(|s| s.1.as_str()), Some(""));
    h.get_by_role_and_label(Role::TextInput, "Search styles")
        .type_text("sw");
    h.run_steps(2);
    let all = searches(&fake);
    let last = all.last().unwrap();
    assert_eq!(last.1, "sw");
    assert!(last.0 > first.last().unwrap().0);
    let limit = fake
        .library_requests
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|r| match r {
            LibraryRequest::Search { query, .. } => Some(query.limit),
            _ => None,
        });
    assert_eq!(limit, Some(500));
}

#[test]
fn enter_on_a_song_row_opens_at_its_tempo() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Swing Fast", Some(("Blue Night", 90.0)))]);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Blue Night").is_some());
    h.key_press(Key::ArrowDown);
    h.key_press(Key::Enter);
    h.run_steps(2);
    let sent = fake.commands();
    assert!(
        sent.iter()
            .any(|c| matches!(c, Command::OpenStyleAt { path, tempo: 9000 }
            if path == &PathBuf::from("/styles/Swing Fast.sty"))),
        "{sent:?}"
    );
    assert!(!browser_open(&h));
}

#[test]
fn enter_on_a_plain_row_opens_the_style() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Rock", None)]);
    h.run_steps(2);
    h.key_press(Key::ArrowDown);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::OpenStyle(p) if p == &PathBuf::from("/styles/Rock.sty"))),
        "{:?}",
        fake.commands()
    );
}

#[test]
fn space_previews_and_esc_stops() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Rock", None)]);
    h.run_steps(2);
    h.key_press(Key::ArrowDown);
    h.key_press(Key::Space);
    h.run_steps(2);
    assert!(
        fake.commands().iter().any(
            |c| matches!(c, Command::Preview(Some(p)) if p == &PathBuf::from("/styles/Rock.sty"))
        ),
        "{:?}",
        fake.commands()
    );
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(matches!(
        fake.commands().last(),
        Some(Command::Preview(None))
    ));
    assert!(!browser_open(&h));
}

#[test]
fn shortcuts_are_suspended_while_open() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Rock", None)]);
    h.run_steps(2);
    h.key_press(Key::ArrowDown);
    h.key_press(Key::Space);
    h.key_press(Key::F5);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .all(|c| !matches!(c, Command::Control(_))),
        "{:?}",
        fake.commands()
    );
}

#[test]
fn ctrl_d_toggles_the_favourite() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Rock", None)]);
    h.run_steps(2);
    h.key_press(Key::ArrowDown);
    h.key_press_modifiers(egui::Modifiers::CTRL, Key::D);
    h.run_steps(2);
    assert_eq!(
        fake.requests(),
        vec![ServiceRequest::ToggleFavourite(
            "/styles/Rock.sty".to_owned()
        )]
    );
}

#[test]
fn no_folders_offers_to_add_one() {
    let (mut h, fake) = harness();
    open(&mut h);
    h.get_by_label("Add a folder…").click();
    h.run_steps(2);
    assert_eq!(fake.requests(), vec![ServiceRequest::AddLibraryFolder]);
}

#[test]
fn stale_results_are_not_shown() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Alpha", None)]);
    h.run_steps(2);
    assert!(h.query_by_label("Alpha").is_some());
    let old = searches(&fake).last().unwrap().0;
    h.get_by_role_and_label(Role::TextInput, "Search styles")
        .type_text("b");
    h.run_steps(2);
    // An answer to the old search arrives late.
    answer_as(&fake, old, vec![hit("Beta", None)]);
    h.run_steps(2);
    assert!(h.query_by_label("Beta").is_none());
    assert!(h.query_by_label("Alpha").is_some());
    answer(&fake, vec![hit("Beta", None)]);
    h.run_steps(2);
    assert!(h.query_by_label("Beta").is_some());
    assert!(h.query_by_label("Alpha").is_none());
}

#[test]
fn the_open_library_action_opens_the_browser() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    h.run_steps(2);
    assert!(!browser_open(&h));
    fake.set(|s| s.open_library += 1);
    h.run_steps(2);
    assert!(browser_open(&h));
    let _ = ControlAction::OpenLibrary;
}

#[test]
fn the_selection_follows_the_style_when_rows_move() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![hit("Alpha", None), hit("Beta", None)]);
    h.run_steps(2);
    h.key_press(Key::ArrowDown);
    h.key_press(Key::ArrowDown);
    h.run_steps(1);
    // A rescan answers the same search with the rows in another order.
    answer(
        &fake,
        vec![hit("Beta", None), hit("Gamma", None), hit("Alpha", None)],
    );
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::OpenStyle(p) if p == &PathBuf::from("/styles/Beta.sty"))),
        "{:?}",
        fake.commands()
    );
}

fn song_hit(name: &str) -> StyleHit {
    StyleHit {
        kind: FileKind::Song,
        path: PathBuf::from(format!("/songs/{name}.mid")),
        name: name.to_owned(),
        folder: "Pop".to_owned(),
        ok: true,
        title: Some(format!("{name} title")),
        bars: Some(64),
        lyrics: true,
        ..StyleHit::default()
    }
}

fn last_kind(fake: &FakeController) -> Option<Option<FileKind>> {
    fake.library_requests
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|r| match r {
            LibraryRequest::Search { query, .. } => Some(query.kind),
            _ => None,
        })
}

#[test]
fn the_style_button_opens_on_styles_and_songs_filter_the_query() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    assert_eq!(last_kind(&fake), Some(Some(FileKind::Style)));
    h.get_by_label("Songs").click();
    h.run_steps(2);
    assert_eq!(last_kind(&fake), Some(Some(FileKind::Song)));
    h.get_by_label("Styles and songs").click();
    h.run_steps(2);
    assert_eq!(last_kind(&fake), Some(None));
}

#[test]
fn enter_on_a_song_opens_it() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    answer(&fake, vec![song_hit("Ballad")]);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Ballad title").is_some());
    h.key_press(Key::ArrowDown);
    h.key_press(Key::Space);
    h.run_steps(2);
    assert!(
        !fake
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Preview(_))),
        "songs are not previewed"
    );
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::OpenSong(p) if p == &PathBuf::from("/songs/Ballad.mid")))
    );
    assert!(!browser_open(&h));
}

#[test]
fn open_a_file_asks_for_a_song_on_songs() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    open(&mut h);
    h.get_by_label("Songs").click();
    h.run_steps(2);
    h.get_by_label("Open file…").click();
    h.run_steps(2);
    assert_eq!(fake.requests(), vec![ServiceRequest::OpenSong]);
}

#[test]
fn the_open_songs_action_opens_the_browser_on_songs() {
    let (mut h, fake) = harness();
    with_folders(&fake);
    h.run_steps(2);
    fake.set(|s| s.open_songs += 1);
    h.run_steps(2);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Search songs")
            .is_some()
    );
    assert_eq!(last_kind(&fake), Some(Some(FileKind::Song)));
}

#[test]
fn song_actions_are_bindable_and_named() {
    let t = fk_app::i18n::I18n::new(Some("en-US"));
    let all = fk_app::ui::format::bindable_actions();
    for (a, name) in [
        (ControlAction::SongPlayPause, "Song play / pause"),
        (ControlAction::SongStop, "Song stop"),
        (ControlAction::SongBarBack, "Song: previous bar"),
        (ControlAction::SongBarForward, "Song: next bar"),
        (ControlAction::SongTempoUp, "Song tempo up"),
        (ControlAction::SongTempoDown, "Song tempo down"),
        (ControlAction::OpenSongs, "Open the songs"),
    ] {
        assert!(all.contains(&a), "{a:?}");
        assert_eq!(fk_app::ui::format::action_name(&t, a), name);
    }
}
