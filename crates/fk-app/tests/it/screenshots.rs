#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The screenshots of the README and the user guide, from a scripted scene
//! on a fake controller, rendered with wgpu (feature `screenshots`; run by
//! `scripts/site/screenshots.sh`).
//!
//! `FK_SHOTS_LANG` picks the interface locale (default `en-US`) and
//! `FK_SHOTS_OUT` the folder (default `docs/images`): `main-screen.png`
//! and `guide/*.png` go there. Every label clicked is looked up in the
//! locale, so the same scene runs in every language.

use std::path::PathBuf;
use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fk_app::i18n::{Arg, I18n};
use fk_app::ui::app::AppUi;
use fk_engine::SongState;
use fk_engine::audio::{AudioReport, AudioStatus};
use fk_engine::editor::{EditorView, PartSetup, RecordedNote, SectionView};
use fk_engine::score::SongScore;
use fk_engine::snapshot::{
    AudioHost, Front, LoopView, PartSound, SongChannel, SongInfo, SourceInfo, StyleInfo,
};
use fk_engine::telemetry_set as set;
use fk_library::{FileKind, LibraryView, StyleHit};
use fk_midi::{LyricLine, Lyrics, Syllable};
use fk_model::chord::ChordType;
use fk_model::chord_loop::LoopLight;
use fk_model::config::Config;
use fk_model::control::SoundChoice;
use fk_model::organ::OrganSettings;
use fk_model::registration::{Bank, Registration};
use fk_model::score::ScoreNote;
use fk_model::section::{BREAK, Section, Variation};
use fk_model::setlist::{Setlist, SetlistEntry};

use crate::fake::FakeController;

type H = Harness<'static, AppUi>;

/// The window's size in the images.
const W: f32 = 1280.0;
const HEIGHT: f32 = 800.0;
/// The test harness draws the interface inside an 8-point margin; the
/// images are cut to the window inside it.
const MARGIN: f32 = 8.0;

fn lang() -> String {
    std::env::var("FK_SHOTS_LANG").unwrap_or_else(|_| "en-US".to_owned())
}

fn out() -> PathBuf {
    std::env::var_os("FK_SHOTS_OUT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images"),
        PathBuf::from,
    )
}

fn t() -> I18n {
    I18n::new(Some(&lang()))
}

fn tr(key: &str) -> String {
    t().tr(key)
}

fn tr_args(key: &str, args: &[(&str, Arg)]) -> String {
    t().tr_args(key, args)
}

/// The interface on the scene, in the chosen language, `height` points tall.
fn scene(height: f32) -> (H, Arc<FakeController>) {
    let fake = Arc::new(FakeController::default());
    stage_the_scene(&fake);
    let app = AppUi::new(fake.clone(), t());
    let mut h = Harness::builder()
        .with_size(egui::vec2(W + 2.0 * MARGIN, height + 2.0 * MARGIN))
        .with_step_dt(0.02)
        .with_render_cursor(false)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut AppUi| {
                // The window's own background, as eframe clears it, under
                // views that leave part of the window unpainted (stage).
                let screen = ui.ctx().content_rect();
                let fill = ui.visuals().panel_fill;
                ui.painter().rect_filled(screen, 0.0, fill);
                app.ui(ui);
            },
            app,
        );
    h.run_steps(4);
    (h, fake)
}

fn save(h: &mut H, name: &str) {
    h.run_steps(6);
    let image = h.render().expect("render the frame");
    let m = MARGIN as u32;
    let window =
        image::imageops::crop_imm(&image, m, m, image.width() - 2 * m, image.height() - 2 * m)
            .to_image();
    let path = out().join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    window.save(&path).expect("write the PNG");
    eprintln!("screenshots: {}", path.display());
}

fn click(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(4);
}

fn click_button(h: &mut H, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(4);
}

fn part(n: usize) -> String {
    tr(["part-right1", "part-right2", "part-right3", "part-left"][n])
}

// ------------------------------------------------------------- the scene

fn pop_ballad() -> StyleInfo {
    use Variation::*;
    StyleInfo {
        path: PathBuf::from("/music/styles/Pop/Pop Ballad.sty"),
        name: "Pop Ballad".into(),
        sections: vec![
            Section::Intro(A),
            Section::Intro(B),
            Section::Intro(C),
            Section::Main(A),
            Section::Main(B),
            Section::Main(C),
            Section::Main(D),
            Section::Fill { from: A, to: A },
            Section::Fill { from: B, to: B },
            Section::Fill { from: C, to: C },
            Section::Fill { from: D, to: D },
            BREAK,
            Section::Ending(A),
            Section::Ending(B),
            Section::Ending(C),
        ],
        tempo: 7_600,
        presets: 4,
        time_signature: (4, 4),
    }
}

fn sources() -> Vec<SourceInfo> {
    let gm = [
        (0, 0, "Grand Piano"),
        (0, 4, "Electric Piano"),
        (0, 16, "Drawbar Organ"),
        (0, 24, "Nylon Guitar"),
        (0, 25, "Steel Guitar"),
        (0, 33, "Fingered Bass"),
        (0, 48, "Strings"),
        (0, 52, "Choir Aahs"),
        (0, 56, "Trumpet"),
        (0, 65, "Alto Sax"),
        (0, 73, "Flute"),
        (0, 89, "Warm Pad"),
        (128, 0, "Standard Kit"),
    ];
    vec![
        SourceInfo {
            path: PathBuf::from("/music/sounds/General MIDI set.sf2"),
            name: "General MIDI set".into(),
            presets: gm
                .iter()
                .map(|(b, p, n)| (*b, *p, (*n).to_owned()))
                .collect(),
            memory: 148 << 20,
            warnings: 0,
        },
        SourceInfo {
            path: PathBuf::from("/music/sounds/Concert Grand.sfz"),
            name: "Concert Grand".into(),
            presets: vec![(0, 0, "Concert Grand".to_owned())],
            memory: 512 << 20,
            warnings: 0,
        },
    ]
}

fn banks() -> Vec<Bank> {
    let reg = |name: &str| {
        Some(Registration {
            name: name.to_owned(),
            ..Registration::default()
        })
    };
    let mut gig = Bank::new("Friday gig");
    gig.slots = vec![
        reg("Opening"),
        reg("Ballad"),
        reg("Bossa"),
        reg("Swing"),
        None,
        reg("Encore"),
        None,
        None,
    ];
    vec![gig, Bank::new("Practice")]
}

fn setlists() -> Vec<Setlist> {
    let entry = |slot: u8, note: &str| SetlistEntry {
        bank: "Friday gig".to_owned(),
        slot,
        note: note.to_owned(),
        ..SetlistEntry::default()
    };
    let mut friday = Setlist::new("Friday");
    friday.entries = vec![
        entry(0, "Count in four"),
        entry(1, "Key of C, slow start"),
        entry(2, ""),
        entry(3, "Long ending"),
        entry(5, "Only if asked"),
    ];
    vec![friday]
}

fn line(words: &[(u64, &str)], paragraph: bool) -> LyricLine {
    LyricLine {
        syllables: words
            .iter()
            .map(|(tick, w)| Syllable {
                tick: *tick,
                text: (*w).to_owned(),
            })
            .collect(),
        paragraph,
    }
}

/// Lyrics written for the scene.
fn lyrics() -> Lyrics {
    const BAR: u64 = 1920;
    Lyrics {
        lines: vec![
            line(
                &[
                    (BAR, "The "),
                    (BAR + 480, "lights "),
                    (BAR + 960, "are "),
                    (BAR + 1440, "low"),
                ],
                false,
            ),
            line(
                &[
                    (3 * BAR, "the "),
                    (3 * BAR + 480, "night "),
                    (3 * BAR + 960, "is "),
                    (3 * BAR + 1440, "young"),
                ],
                false,
            ),
            line(
                &[
                    (5 * BAR, "play "),
                    (5 * BAR + 480, "me "),
                    (5 * BAR + 960, "the "),
                    (5 * BAR + 1440, "song"),
                ],
                false,
            ),
            line(
                &[
                    (7 * BAR, "we "),
                    (7 * BAR + 480, "have "),
                    (7 * BAR + 960, "always "),
                    (7 * BAR + 1440, "sung"),
                ],
                true,
            ),
        ],
        title: Some("Evening Song".to_owned()),
        melody: Some(3),
        ..Lyrics::default()
    }
}

fn score() -> SongScore {
    const Q: u64 = 480;
    let notes = |keys: &[u8], len: u64| -> Vec<ScoreNote> {
        keys.iter()
            .enumerate()
            .map(|(i, k)| ScoreNote {
                start: i as u64 * len,
                end: (i as u64 + 1) * len,
                key: *k,
            })
            .collect()
    };
    let mut channels = vec![Vec::new(); 16];
    channels[0] = notes(
        &[
            48, 55, 52, 55, 45, 52, 48, 52, 41, 48, 45, 48, 43, 50, 47, 50,
        ],
        2 * Q,
    );
    channels[3] = notes(
        &[
            72, 74, 76, 79, 76, 74, 72, 69, 72, 74, 76, 77, 76, 74, 72, 71, 72, 76, 79, 81, 79, 77,
            76, 74, 72, 71, 69, 71, 72, 74, 72, 72,
        ],
        Q,
    );
    SongScore {
        ticks_per_quarter: 480,
        meters: vec![(0, 4, 4)],
        keys: vec![(0, 0)],
        channels,
        melody: Some(3),
        length: 32 * Q,
    }
}

fn song() -> SongInfo {
    let mut channels = vec![SongChannel::default(); 16];
    let mut set = |ch: usize, sound: &str| {
        channels[ch] = SongChannel {
            has_notes: true,
            sound: Some(sound.to_owned()),
        };
    };
    set(0, "Grand Piano");
    set(1, "Fingered Bass");
    set(2, "Strings");
    set(3, "Flute");
    set(4, "Nylon Guitar");
    set(9, "Standard Kit");
    SongInfo {
        path: PathBuf::from("/music/songs/Evening Song.mid"),
        name: "Evening Song".to_owned(),
        title: Some("Evening Song".to_owned()),
        lyrics: Arc::new(lyrics()),
        bars: 64,
        channels,
        score: Some(Arc::new(score())),
    }
}

/// Everything the main screen shows: a style playing Main B on a C major
/// seventh, three keyboard parts with sounds, a bank of registrations and
/// a setlist.
fn stage_the_scene(fake: &FakeController) {
    let mut c = Config::default();
    c.sound.sources = sources()
        .iter()
        .map(|s| s.path.display().to_string())
        .collect();
    c.library.folders = vec!["/music/styles".to_owned(), "/music/songs".to_owned()];
    fake.set(|s| {
        s.config = Arc::new(c);
        s.style = Some(pop_ballad());
        s.sources = sources();
        s.keyboard = [
            Some("Grand Piano".to_owned()),
            Some("Strings".to_owned()),
            None,
            Some("Fingered Bass".to_owned()),
        ];
        s.keyboard_choices = [Some(0), Some(48), None, Some(33)].map(|program| {
            program.map(|program| SoundChoice {
                source: "General MIDI set".into(),
                bank: 0,
                program,
            })
        });
        s.style_sounds = [
            (8, 0, "Standard Kit"),
            (9, 0, "Standard Kit"),
            (10, 33, "Fingered Bass"),
            (11, 4, "Electric Piano"),
            (12, 24, "Nylon Guitar"),
            (13, 89, "Warm Pad"),
            (14, 48, "Strings"),
            (15, 73, "Flute"),
        ]
        .iter()
        .map(|(ch, program, name)| PartSound {
            channel: *ch,
            bank: if *ch < 10 { 128 } else { 0 },
            program: *program,
            sound: Some((*name).to_owned()),
            level: fk_model::soundmap::Fallback::Exact,
        })
        .collect();
        s.transport.accompaniment = true;
        s.transport.sync_start = false;
        s.transport.variation = 1;
        s.ports = vec![("USB MIDI keyboard".to_owned(), true)];
        s.audio = Some(AudioReport {
            status: AudioStatus::Running {
                rate: 48_000,
                block: 128,
            },
            realtime: Some(true),
            xruns: 0,
            contention: 0,
        });
        s.audio_devices = vec![AudioHost {
            name: "Default".to_owned(),
            devices: vec!["Speakers".to_owned(), "USB audio interface".to_owned()],
            inputs: vec!["USB audio interface".to_owned()],
        }]
        .into();
        s.banks = Arc::new(banks());
        s.recalled = Some(("Friday gig".to_owned(), 1));
        s.setlists = Arc::new(setlists());
        s.setlist_entry = Some(1);
        s.song_ratio = 100;
        // The bass pulled down on the part mixer.
        s.style_overrides[2] = Some(78);
    });
    let tel = &fake.telemetry;
    set::tempo(tel, 7_600);
    set::bar(tel, 9);
    set::beat(tel, 2);
    set::section(tel, u32::from(Section::Main(Variation::B).index()));
    let chords = LoopView {
        looping: LoopLight::On,
        bar: 3,
        bars: 8,
        next: 5 * 64 + ChordType::Major as u32 + 1,
        ..LoopView::default()
    };
    set::chord_loop(tel, chords.bits());
    set::pending(tel, u32::MAX);
    set::chord(tel, ChordType::Maj7 as u32 + 1);
    // C, E, G and B in the left hand; E and G above.
    set::keys_low(tel, (1 << 48) | (1 << 52) | (1 << 55) | (1 << 59));
    set::keys_high(tel, (1 << (76 - 64)) | (1 << (79 - 64)));
    set::voices(tel, 41);
    set::load_permille(tel, 140);
    // The style's own part volumes, the bass overridden.
    let pack = |v: [u8; 8]| v.iter().rev().fold(0u64, |w, b| (w << 8) | u64::from(*b));
    set::style_volumes(tel, pack([100, 96, 78, 88, 80, 72, 100, 92]));
    set::song_volumes_low(tel, pack([100, 90, 84, 100, 76, 100, 100, 100]));
    set::song_volumes_high(tel, pack([100, 110, 100, 100, 100, 100, 100, 100]));
    with_library(fake);
}

fn with_song(fake: &FakeController) {
    fake.set(|s| {
        s.song = Some(song());
        s.front = Front::Song;
    });
    set::song_state(&fake.telemetry, SongState::Playing as u32);
    set::song_bar(&fake.telemetry, 4);
    set::song_beat(&fake.telemetry, 1);
    set::song_tick(&fake.telemetry, 3 * 1920 + 240);
    set::song_tempo(&fake.telemetry, 9_200);
}

fn library_rows() -> Vec<StyleHit> {
    let style = |name: &str, folder: &str, bpm: f32, meter: (u8, u8)| StyleHit {
        kind: FileKind::Style,
        path: PathBuf::from(format!("/music/styles/{folder}/{name}.sty")),
        name: name.to_owned(),
        folder: folder.to_owned(),
        tempo_bpm: Some(bpm),
        time_signature: Some(meter),
        ok: true,
        ..StyleHit::default()
    };
    let song = |name: &str, bars: u32, lyrics: bool| StyleHit {
        kind: FileKind::Song,
        path: PathBuf::from(format!("/music/songs/{name}.mid")),
        name: name.to_owned(),
        title: Some(name.to_owned()),
        folder: "Songs".to_owned(),
        bars: Some(bars),
        lyrics,
        tempo_bpm: Some(92.0),
        time_signature: Some((4, 4)),
        ok: true,
        ..StyleHit::default()
    };
    vec![
        style("Pop Ballad", "Pop", 76.0, (4, 4)),
        style("Soft Rock", "Pop", 104.0, (4, 4)),
        style("Bossa", "Latin", 128.0, (4, 4)),
        style("Cha Cha", "Latin", 120.0, (4, 4)),
        style("Salsa", "Latin", 180.0, (4, 4)),
        style("Swing", "Jazz", 140.0, (4, 4)),
        style("Jazz Waltz", "Jazz", 150.0, (3, 4)),
        style("Slow Blues", "Jazz", 66.0, (12, 8)),
        style("Country Shuffle", "Country", 118.0, (4, 4)),
        style("Viennese Waltz", "Ballroom", 174.0, (3, 4)),
        song("Evening Song", 64, true),
        song("Morning Walk", 48, false),
    ]
}

fn with_library(fake: &FakeController) {
    let rows = library_rows();
    let mut v = LibraryView::clone(&fake.library_view.load());
    v.count = rows.len();
    v.folders = vec![
        "Pop".to_owned(),
        "Latin".to_owned(),
        "Jazz".to_owned(),
        "Country".to_owned(),
        "Ballroom".to_owned(),
        "Songs".to_owned(),
    ];
    v.results = rows.into();
    // Answers whatever search the browser asks first.
    v.results_seq = 1;
    fake.library_view.store(Arc::new(v));
    fake.favourites.store(Arc::new(vec![
        "/music/styles/Pop/Pop Ballad.sty".to_owned(),
    ]));
}

fn editor() -> EditorView {
    const BAR: u32 = 1920;
    let section = |s, bars: u32| SectionView {
        section: s,
        bars,
        length_ticks: bars * BAR,
        parts: [false; 8],
        notes: Default::default(),
        chords: [None; 8],
        rules: std::array::from_fn(|p| {
            Some(fk_model::transpose::ChannelRules::default_for_part(p as u8))
        }),
    };
    let mut a = section(Section::Main(Variation::A), 4);
    let note = |start: u32, len: u32, key: u8, vel: u8| RecordedNote {
        start,
        end: start + len,
        key,
        vel,
    };
    // Drums: kick and snare; bass: roots; chord part: a pattern.
    a.parts[0] = true;
    a.notes[0] = (0..16)
        .flat_map(|beat| {
            let at = beat * 480;
            let mut v = vec![note(at, 120, 42, 80)];
            v.push(if beat % 2 == 0 {
                note(at, 120, 36, 110)
            } else {
                note(at, 120, 38, 100)
            });
            v
        })
        .collect();
    a.parts[2] = true;
    a.notes[2] = (0..4)
        .flat_map(|bar| {
            let at = bar * BAR;
            vec![
                note(at, 720, 36, 100),
                note(at + 960, 480, 43, 90),
                note(at + 1440, 480, 40, 90),
            ]
        })
        .collect();
    a.parts[3] = true;
    a.notes[3] = (0..8)
        .flat_map(|half| {
            let at = half * 960 + 240;
            vec![
                note(at, 480, 60, 80),
                note(at, 480, 64, 80),
                note(at, 480, 67, 80),
            ]
        })
        .collect();
    EditorView {
        name: "My Ballad".into(),
        path: None,
        dirty: true,
        tempo: 7_600,
        meter: (4, 4),
        ticks_per_quarter: 480,
        sections: vec![
            section(Section::Intro(Variation::A), 2),
            a,
            section(Section::Main(Variation::B), 4),
            section(
                Section::Fill {
                    from: Variation::A,
                    to: Variation::A,
                },
                1,
            ),
            section(Section::Ending(Variation::A), 2),
        ],
        setups: [PartSetup::default(); 8],
        source: None,
        recording: None,
        playing: None,
        can_undo: true,
        can_redo: false,
    }
}

// ------------------------------------------------------------- the shots

#[test]
fn main_screen() {
    let (mut h, _) = scene(HEIGHT);
    save(&mut h, "main-screen.png");
}

#[test]
fn library() {
    let (mut h, _) = scene(HEIGHT);
    click(
        &mut h,
        &tr_args("header-style", &[("name", Arg::from("Pop Ballad"))]),
    );
    save(&mut h, "guide/library.png");
}

#[test]
fn setlist_editor() {
    let (mut h, _) = scene(HEIGHT);
    click(&mut h, &tr("setlist-open"));
    save(&mut h, "guide/setlists.png");
}

#[test]
fn stage() {
    let (mut h, fake) = scene(HEIGHT);
    with_song(&fake);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = Arc::new(c);
    });
    save(&mut h, "guide/stage.png");
}

#[test]
fn song_and_lyrics() {
    let (mut h, fake) = scene(HEIGHT);
    with_song(&fake);
    save(&mut h, "guide/song.png");
}

#[test]
fn score_view() {
    let (mut h, fake) = scene(HEIGHT);
    with_song(&fake);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.score.show_song = true;
        s.config = Arc::new(c);
    });
    save(&mut h, "guide/score.png");
}

#[test]
fn sound_picker() {
    let (mut h, _) = scene(HEIGHT);
    let label = tr_args(
        "part-sound",
        &[("part", Arg::from(part(1))), ("name", Arg::from("Strings"))],
    );
    click(&mut h, &label);
    save(&mut h, "guide/sound-picker.png");
}

#[test]
fn organ() {
    let (mut h, fake) = scene(HEIGHT);
    fake.set(|s| s.organs[0] = Some(OrganSettings::default()));
    h.run_steps(2);
    let label = tr_args(
        "part-sound",
        &[
            ("part", Arg::from(part(0))),
            ("name", Arg::from(tr("part-organ"))),
        ],
    );
    click(&mut h, &label);
    save(&mut h, "guide/organ.png");
}

#[test]
fn arpeggiator() {
    let (mut h, _) = scene(HEIGHT);
    let label = tr_args(
        "arp-of",
        &[
            ("part", Arg::from(part(0))),
            ("state", Arg::from(tr("arp-state-off"))),
        ],
    );
    click(&mut h, &label);
    save(&mut h, "guide/arpeggiator.png");
}

#[test]
fn style_editor() {
    // Taller, so the note grid shows under the parts.
    let (mut h, fake) = scene(1100.0);
    fake.set(|s| s.editor = Some(Arc::new(editor())));
    h.run_steps(2);
    click_button(&mut h, &tr("editor-open"));
    // The editor names sections as the style file does, in every language.
    click_button(&mut h, "Main A");
    save(&mut h, "guide/style-editor.png");
}

#[test]
fn settings() {
    for (key, file) in [
        ("settings-audio", "settings-audio"),
        ("settings-midi", "settings-midi"),
        ("settings-controls", "settings-controls"),
        ("settings-arranger", "settings-arranger"),
        ("settings-sound", "settings-sound"),
        ("settings-library", "settings-library"),
        ("settings-interface", "settings-interface"),
    ] {
        let (mut h, _) = scene(HEIGHT);
        click(&mut h, &tr("settings-open"));
        click_button(&mut h, &tr(key));
        save(&mut h, &format!("guide/{file}.png"));
    }
}

#[test]
fn about() {
    let (mut h, _) = scene(HEIGHT);
    click(&mut h, &tr("about-open"));
    save(&mut h, "guide/about.png");
}
