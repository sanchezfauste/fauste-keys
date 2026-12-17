use std::sync::Arc;

use assert_no_alloc::assert_no_alloc;
use fk_backends::AudioCallback;
use fk_engine::{Render, RenderCommand, RenderHandle, SONG, SongRequest, SongState};
use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;

use crate::support::{
    BLOCK, marked, near, off, on, render, run, send, song, song_note_frames, song_sounds, style,
    tempo,
};

fn load(
    h: &mut RenderHandle,
    events: &[(u32, Vec<u8>)],
    programs: u8,
) -> Arc<fk_engine::SongSounds> {
    let sounds = song_sounds(programs);
    send(
        h,
        RenderCommand::LoadSong {
            song: song(events),
            sounds: Arc::clone(&sounds),
        },
    );
    sounds
}

fn play(h: &mut RenderHandle) {
    send(h, RenderCommand::Song(SongRequest::PlayPause));
}

fn song_voices(r: &Render) -> usize {
    r.voices_held().filter(|v| v.0 == SONG).count()
}

fn logged(r: &Render, want: MidiMessage) -> Vec<u64> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == SONG && e.msg == want)
        .map(|e| e.frame)
        .collect()
}

#[test]
fn a_loaded_song_waits_stopped() {
    let (mut r, mut h) = render();
    load(&mut h, &[(0, on(0, 60)), (480, off(0, 60))], 1);
    run(&mut r, 48_000);
    assert!(song_note_frames(&r, 60).is_empty());
    assert_eq!(r.song_state(), SongState::Stopped);
}

#[test]
fn song_notes_follow_the_tempo_map() {
    let (mut r, mut h) = render();
    load(
        &mut h,
        &[
            (0, tempo(500_000)),
            (960, tempo(1_000_000)),
            (0, on(0, 60)),
            (100, off(0, 60)),
            (960, on(0, 62)),
            (1000, off(0, 62)),
            (1440, on(0, 64)),
            (1500, off(0, 64)),
        ],
        1,
    );
    play(&mut h);
    run(&mut r, 120_000);
    near(&song_note_frames(&r, 60), &[0]);
    near(&song_note_frames(&r, 62), &[48_000]);
    near(&song_note_frames(&r, 64), &[96_000]);
}

#[test]
fn tempo_ratio_scales_time() {
    let (mut r, mut h) = render();
    load(&mut h, &[(960, on(0, 62)), (1000, off(0, 62))], 1);
    send(&mut h, RenderCommand::Song(SongRequest::SetTempoRatio(200)));
    play(&mut h);
    run(&mut r, 48_000);
    near(&song_note_frames(&r, 62), &[24_000]);
}

#[test]
fn program_change_switches_instrument_at_its_tick() {
    let (mut r, mut h) = render();
    let sounds = load(
        &mut h,
        &[
            (0, on(0, 60)),
            (100, off(0, 60)),
            (479, vec![0xC0, 1]),
            (480, on(0, 62)),
            (600, off(0, 62)),
        ],
        2,
    );
    let first = sounds.sounds[0].instrument.clone().unwrap();
    let second = sounds.sounds[1].instrument.clone().unwrap();
    play(&mut h);
    run(&mut r, 23_900);
    assert!(Arc::ptr_eq(r.instrument(SONG, 0).unwrap(), &first));
    run(&mut r, 256);
    assert!(Arc::ptr_eq(r.instrument(SONG, 0).unwrap(), &second));
    assert_eq!(song_note_frames(&r, 62).len(), 1);
    assert!(
        !r.event_log()
            .iter()
            .any(|e| usize::from(e.group) == SONG
                && matches!(e.msg, MidiMessage::ProgramChange { .. })),
        "program changes are not forwarded to the synth"
    );
}

#[test]
fn pause_and_seek_leave_no_voice_held() {
    let events = [
        (0, vec![0xB0, 64, 127]),
        (0, on(0, 60)),
        (0, on(1, 64)),
        (7680, off(0, 60)),
        (7680, off(1, 64)),
    ];
    for req in [
        SongRequest::PlayPause,
        SongRequest::Seek(2),
        SongRequest::Stop,
    ] {
        let (mut r, mut h) = render();
        load(&mut h, &events, 1);
        play(&mut h);
        run(&mut r, 4_800);
        assert!(song_voices(&r) > 0, "notes sound before {req:?}");
        send(&mut h, RenderCommand::Song(req));
        run(&mut r, BLOCK);
        if req == SongRequest::Seek(2) {
            assert_eq!(r.song_state(), SongState::Playing);
        }
        assert_eq!(song_voices(&r), 0, "after {req:?}");
        assert!(
            !logged(
                &r,
                MidiMessage::ControlChange {
                    ch: 0,
                    cc: 64,
                    value: 0
                }
            )
            .is_empty(),
            "the damper is lifted after {req:?}"
        );
    }
}

#[test]
fn play_after_seek_restores_controllers() {
    let (mut r, mut h) = render();
    load(
        &mut h,
        &[
            (0, vec![0xB0, 7, 40]),
            (3840, on(0, 60)),
            (3900, off(0, 60)),
        ],
        1,
    );
    send(&mut h, RenderCommand::Song(SongRequest::Seek(3)));
    run(&mut r, BLOCK);
    assert_eq!(r.song_state(), SongState::Paused);
    assert_eq!(r.song_position(), Some((3, 1)));
    r.clear_event_log();
    play(&mut h);
    run(&mut r, 4_800);
    let cc = logged(
        &r,
        MidiMessage::ControlChange {
            ch: 0,
            cc: 7,
            value: 40,
        },
    );
    let note = song_note_frames(&r, 60);
    assert_eq!(cc.len(), 1);
    assert_eq!(note.len(), 1);
    assert!(cc[0] <= note[0]);
}

#[test]
fn transpose_while_playing_ends_notes_where_they_started() {
    let (mut r, mut h) = render();
    load(
        &mut h,
        &[
            (0, on(0, 60)),
            (960, off(0, 60)),
            (1000, on(0, 60)),
            (1000, on(9, 36)),
            (1100, off(0, 60)),
            (1100, off(9, 36)),
        ],
        1,
    );
    play(&mut h);
    run(&mut r, 24_000);
    send(&mut h, RenderCommand::Transport(Request::Transpose(2)));
    run(&mut r, 36_000);
    assert_eq!(
        logged(
            &r,
            MidiMessage::NoteOff {
                ch: 0,
                key: 60,
                vel: 0
            }
        )
        .len(),
        1
    );
    assert_eq!(song_note_frames(&r, 62).len(), 1);
    assert_eq!(song_note_frames(&r, 36).len(), 1, "drums never move");
    assert_eq!(song_note_frames(&r, 38).len(), 0);
}

#[test]
fn mute_and_solo_silence_channels() {
    let (mut r, mut h) = render();
    load(
        &mut h,
        &[
            (0, on(0, 60)),
            (0, on(1, 64)),
            (960, on(0, 61)),
            (960, on(1, 65)),
            (960, on(2, 67)),
            (1900, off(0, 60)),
            (1900, off(1, 64)),
            (1900, off(0, 61)),
            (1900, off(1, 65)),
            (1900, off(2, 67)),
        ],
        1,
    );
    play(&mut h);
    run(&mut r, 4_800);
    send(&mut h, RenderCommand::Song(SongRequest::SetMute(1, true)));
    run(&mut r, BLOCK);
    assert_eq!(
        logged(
            &r,
            MidiMessage::NoteOff {
                ch: 1,
                key: 64,
                vel: 0
            }
        )
        .len(),
        1
    );
    send(&mut h, RenderCommand::Song(SongRequest::SetSolo(2, true)));
    run(&mut r, 48_000);
    assert!(song_note_frames(&r, 61).is_empty());
    assert!(song_note_frames(&r, 65).is_empty());
    assert_eq!(song_note_frames(&r, 67).len(), 1);
}

#[test]
fn starting_the_song_stops_the_style_and_starting_the_style_pauses_the_song() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![marked(Section::Main(Variation::A), 70)])),
    );
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    run(&mut r, BLOCK);
    assert!(r.position().is_some());
    load(&mut h, &[(0, on(0, 60)), (96_000, off(0, 60))], 1);
    run(&mut r, BLOCK);
    assert!(r.position().is_some(), "loading leaves the style playing");
    play(&mut h);
    run(&mut r, BLOCK);
    assert_eq!(r.position(), None, "R34: the style stopped at once");
    assert_eq!(r.song_state(), SongState::Playing);
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    run(&mut r, BLOCK);
    assert!(r.position().is_some());
    assert_eq!(r.song_state(), SongState::Paused);
}

#[test]
fn keys_do_not_start_the_style_while_the_song_plays() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![marked(Section::Main(Variation::A), 70)])),
    );
    load(&mut h, &[(0, on(0, 60)), (96_000, off(0, 60))], 1);
    play(&mut h);
    run(&mut r, BLOCK);
    // Sync start is on by default: a chord-zone key would start the style.
    let _ = h.input.push(fk_engine::InputEvent {
        message: MidiMessage::NoteOn {
            ch: 0,
            key: 40,
            vel: 90,
        },
        arrival_us: 0,
    });
    run(&mut r, BLOCK);
    assert_eq!(r.position(), None);
    assert_eq!(r.song_state(), SongState::Playing);
}

#[test]
fn the_song_ends_stopped_at_its_start() {
    let (mut r, mut h) = render();
    load(&mut h, &[(0, on(0, 60)), (480, off(0, 60))], 1);
    play(&mut h);
    run(&mut r, 48_000);
    assert_eq!(r.song_state(), SongState::Stopped);
    assert_eq!(r.song_position(), Some((1, 1)));
    assert_eq!(song_voices(&r), 0);
}

#[test]
fn panic_stops_the_song() {
    let (mut r, mut h) = render();
    load(&mut h, &[(0, on(0, 60)), (96_000, off(0, 60))], 1);
    play(&mut h);
    run(&mut r, 4_800);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, BLOCK);
    assert_eq!(r.song_state(), SongState::Stopped);
    assert_eq!(song_voices(&r), 0);
}

#[test]
fn the_song_render_does_not_allocate() {
    let (mut r, mut h) = render();
    let mut events = vec![(0, vec![0xB0, 7, 100])];
    for i in 0..64u32 {
        events.push((i * 240, on(0, 60 + (i % 12) as u8)));
        events.push((i * 240 + 200, off(0, 60 + (i % 12) as u8)));
        events.push((i * 240 + 100, vec![0xC0, (i % 2) as u8]));
    }
    load(&mut h, &events, 2);
    let mut buf = vec![0.0f32; BLOCK * 2];
    r.process(&mut buf, BLOCK, 2);
    assert_no_alloc(|| {
        play(&mut h);
        for i in 0..400 {
            if i == 100 {
                send(&mut h, RenderCommand::Song(SongRequest::Seek(2)));
            }
            if i == 200 {
                play(&mut h);
            }
            if i == 220 {
                play(&mut h);
            }
            r.process(&mut buf, BLOCK, 2);
        }
    });
}

mod conductor {
    use fk_engine::SONG;
    use fk_engine::conductor::Command;
    use fk_engine::snapshot::Front;
    use fk_engine::{SongRequest, SongState};
    use fk_model::config::Config;
    use fk_model::control::ControlAction;
    use fk_model::section::Variation;
    use fk_model::transport::Request;

    use crate::conductor::Rig;
    use crate::support::{off, on, sf2_file, song_bytes, song_note_frames, style_file};

    fn long_song() -> Vec<u8> {
        song_bytes(&[
            (0, on(0, 60)),
            (0, on(9, 36)),
            (100, off(9, 36)),
            (96_000, off(0, 60)),
        ])
    }

    fn state(rig: &Rig) -> SongState {
        SongState::from_u32(rig.h.telemetry.song_state())
    }

    fn with_song(cfg: Config) -> Rig {
        let mut rig = Rig::new(cfg);
        let p = rig.file("Ballad.mid", &long_song());
        rig.send(Command::OpenSong(p));
        rig.tick(10);
        rig
    }

    #[test]
    fn open_song_carries_its_lyrics_and_title() {
        let lyr = |t: &[u8]| fk_midi::testing::meta(0x05, t);
        let bytes = song_bytes(&[
            (0, fk_midi::testing::meta(0x01, b"@TBallad title")),
            (0, on(0, 60)),
            (0, lyr(b"One ")),
            (240, lyr(b"line\r")),
            (480, lyr(b"Two")),
            (960, off(0, 60)),
        ]);
        let mut rig = Rig::new(Config::default());
        let p = rig.file("Ballad.mid", &bytes);
        rig.send(Command::OpenSong(p));
        rig.tick(10);
        rig.tick(10);
        let snap = rig.snap();
        let song = snap.song.as_ref().unwrap();
        assert_eq!(song.lyrics.lines.len(), 2);
        assert_eq!(song.lyrics.lines[0].text(), "One line");
        assert_eq!(song.title.as_deref(), Some("Ballad title"));
        let score = song
            .score
            .as_ref()
            .expect("the score's notes reach the snapshot");
        assert_eq!(score.channels[0].len(), 1);
    }

    #[test]
    fn open_song_loads_it_stopped_and_in_front() {
        let mut rig = with_song(Config::default());
        for _ in 0..50 {
            rig.tick(10);
        }
        let snap = rig.snap();
        let song = snap.song.as_ref().unwrap();
        assert_eq!(song.name, "Ballad");
        assert_eq!(song.channels.len(), 16);
        assert!(song.channels[0].has_notes && song.channels[9].has_notes);
        assert!(!song.channels[1].has_notes);
        assert_eq!(snap.front, Front::Song);
        assert_eq!(state(&rig), SongState::Stopped);
        assert!(song_note_frames(&rig.r, 60).is_empty());
    }

    #[test]
    fn a_song_that_fails_to_load_changes_nothing() {
        let mut rig = Rig::new(Config::default());
        let bad = fk_midi::testing::SmfWriter::new(2, 480)
            .track(&[(0, on(0, 60))])
            .build();
        let p = rig.file("Bad.mid", &bad);
        rig.send(Command::OpenSong(p));
        rig.tick(10);
        let snap = rig.snap();
        assert!(snap.song.is_none());
        assert_eq!(snap.front, Front::Style);
        assert_eq!(snap.messages.len(), 1);
        assert!(snap.loading.is_empty());
    }

    #[test]
    fn start_stop_acts_on_the_front() {
        let mut rig = Rig::new(Config::default());
        let style = rig.file("Pop.sty", &style_file());
        rig.send(Command::OpenStyle(style));
        rig.tick(10);
        rig.send(Command::Transport(Request::StartStop));
        rig.tick(10);
        assert!(rig.r.position().is_some());
        let p = rig.file("Ballad.mid", &long_song());
        rig.send(Command::OpenSong(p));
        rig.tick(10);
        rig.tick(10);
        assert!(
            rig.r.position().is_some(),
            "loading the song leaves the style"
        );
        rig.send(Command::Control(ControlAction::StartStop));
        rig.tick(10);
        rig.tick(10);
        assert_eq!(state(&rig), SongState::Playing);
        assert_eq!(rig.r.position(), None, "R34");
        rig.send(Command::Control(ControlAction::StartStop));
        rig.tick(10);
        rig.tick(10);
        assert_eq!(state(&rig), SongState::Paused);
        assert_eq!(rig.r.position(), None);
    }

    #[test]
    fn section_actions_bring_the_style_back_unless_the_song_plays() {
        let mut rig = with_song(Config::default());
        rig.send(Command::Song(SongRequest::PlayPause));
        rig.tick(10);
        rig.tick(10);
        rig.send(Command::Control(ControlAction::NextVariation));
        rig.tick(10);
        assert_eq!(rig.snap().front, Front::Song);
        rig.send(Command::Song(SongRequest::PlayPause));
        rig.tick(10);
        rig.tick(10);
        assert_eq!(state(&rig), SongState::Paused);
        rig.send(Command::Control(ControlAction::Variation(Variation::B)));
        rig.tick(10);
        assert_eq!(rig.snap().front, Front::Style);
    }

    #[test]
    fn show_style_brings_the_style_back_without_touching_the_transport() {
        let mut rig = with_song(Config::default());
        rig.send(Command::ShowStyle);
        rig.tick(10);
        rig.tick(10);
        assert_eq!(rig.snap().front, Front::Style);
        assert_eq!(rig.snap().transport.variation, 0);
        assert_eq!(rig.h.telemetry.pending(), u32::MAX);
    }

    #[test]
    fn opening_a_song_ends_a_style_preview() {
        let mut rig = Rig::new(Config::default());
        let style = rig.file("Pop.sty", &style_file());
        rig.send(Command::Preview(Some(style)));
        rig.tick(10);
        rig.tick(10);
        assert!(rig.snap().preview.is_some());
        let p = rig.file("Ballad.mid", &long_song());
        rig.send(Command::OpenSong(p));
        rig.tick(10);
        rig.tick(10);
        assert!(rig.snap().preview.is_none());
    }

    #[test]
    fn a_song_shows_the_beats_of_its_meter() {
        let mut rig = Rig::new(Config::default());
        let bytes = song_bytes(&[
            (0, fk_midi::testing::meta(0x58, &[3, 2, 24, 8])),
            (0, on(0, 60)),
            (96_000, off(0, 60)),
        ]);
        let p = rig.file("Waltz.mid", &bytes);
        rig.send(Command::OpenSong(p));
        rig.tick(10);
        rig.tick(10);
        assert_eq!(rig.h.telemetry.song_beats(), 3);
    }

    #[test]
    fn song_actions_drive_the_song() {
        let mut rig = with_song(Config::default());
        let act = |rig: &mut Rig, a: ControlAction| {
            rig.send(Command::Control(a));
            rig.tick(10);
            rig.tick(10);
        };
        act(&mut rig, ControlAction::SongBarForward);
        assert_eq!(rig.h.telemetry.song_bar(), 2);
        act(&mut rig, ControlAction::SongBarBack);
        assert_eq!(rig.h.telemetry.song_bar(), 1);
        act(&mut rig, ControlAction::SongPlayPause);
        assert_eq!(state(&rig), SongState::Playing);
        act(&mut rig, ControlAction::SongStop);
        assert_eq!(state(&rig), SongState::Stopped);
        act(&mut rig, ControlAction::SongTempoUp);
        act(&mut rig, ControlAction::SongTempoUp);
        act(&mut rig, ControlAction::SongTempoDown);
        assert_eq!(rig.snap().song_ratio, 101);
        let before = rig.snap().open_songs;
        act(&mut rig, ControlAction::OpenSongs);
        assert_eq!(rig.snap().open_songs, before + 1);
    }

    #[test]
    fn tempo_keys_change_the_song_ratio_when_in_front() {
        let mut rig = with_song(Config::default());
        let style_tempo = rig.h.telemetry.tempo();
        for _ in 0..3 {
            rig.send(Command::Control(ControlAction::TempoUp));
        }
        rig.tick(10);
        rig.tick(10);
        assert_eq!(rig.snap().song_ratio, 103);
        assert_eq!(rig.h.telemetry.tempo(), style_tempo);
        assert_eq!(rig.h.telemetry.song_tempo(), 12_360);
    }

    #[test]
    fn adding_a_source_resends_the_song_table() {
        let mut rig = with_song(Config::default());
        rig.tick(10);
        assert!(rig.r.instrument(SONG, 0).is_none());
        let gm = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano")]));
        rig.send(Command::AddSource(gm));
        for _ in 0..5 {
            rig.tick(10);
        }
        assert!(rig.r.instrument(SONG, 0).is_some());
        assert_eq!(
            rig.snap().song.as_ref().unwrap().channels[0]
                .sound
                .as_deref(),
            Some("Piano")
        );
    }
}

#[test]
fn a_program_change_waits_for_garbage_room() {
    let mut s = crate::support::settings();
    s.queue_capacity = 4;
    // A short retire list: 1 voice, 1 fade, 48 channels.
    s.synth.max_voices = 1;
    let (mut r, mut h) = Render::new(&s);
    let mut events = vec![(0, on(0, 60)), (60_000, off(0, 60))];
    for i in 1..=2000u32 {
        events.push((i * 2, vec![0xC0, (i % 100) as u8]));
    }
    let sounds = load(&mut h, &events, 100);
    play(&mut h);
    // The garbage is never collected: the queue fills.
    run(&mut r, 240_000);
    assert_eq!(
        h.telemetry.retire_overflows(),
        0,
        "nothing dropped on the audio thread"
    );
    while h.garbage.pop().is_ok() {}
    run(&mut r, BLOCK);
    while h.garbage.pop().is_ok() {}
    run(&mut r, BLOCK);
    // The last program change (2000 → program 0) applies once there is room.
    let want = sounds.sounds[0].instrument.clone().unwrap();
    assert!(Arc::ptr_eq(r.instrument(SONG, 0).unwrap(), &want));
}

#[test]
fn seeking_back_restores_the_first_sound_and_resets_controllers() {
    let (mut r, mut h) = render();
    let sounds = load(
        &mut h,
        &[
            (0, on(0, 60)),
            (100, off(0, 60)),
            (1920, vec![0xC0, 1]),
            (1920, vec![0xE0, 0, 0x60]),
            (1920, on(0, 62)),
            (2000, off(0, 62)),
            (7680, on(0, 64)),
            (7700, off(0, 64)),
        ],
        2,
    );
    let first = sounds.sounds[0].instrument.clone().unwrap();
    play(&mut h);
    run(&mut r, 120_000);
    r.clear_event_log();
    send(&mut h, RenderCommand::Song(SongRequest::Seek(1)));
    run(&mut r, BLOCK);
    assert!(Arc::ptr_eq(r.instrument(SONG, 0).unwrap(), &first));
    assert!(
        !logged(
            &r,
            MidiMessage::ControlChange {
                ch: 0,
                cc: 121,
                value: 0
            }
        )
        .is_empty(),
        "the bend and controllers from later in the song are reset"
    );
}

#[test]
fn muting_lifts_the_damper() {
    let (mut r, mut h) = render();
    load(
        &mut h,
        &[
            (0, vec![0xB0, 64, 127]),
            (0, on(0, 60)),
            (100, off(0, 60)),
            (96_000, off(0, 61)),
        ],
        1,
    );
    play(&mut h);
    run(&mut r, 9_600);
    r.clear_event_log();
    send(&mut h, RenderCommand::Song(SongRequest::SetMute(0, true)));
    run(&mut r, BLOCK);
    assert!(
        !logged(
            &r,
            MidiMessage::ControlChange {
                ch: 0,
                cc: 64,
                value: 0
            }
        )
        .is_empty()
    );
}
