use std::sync::Arc;

use assert_no_alloc::assert_no_alloc;
use fk_midi::MidiMessage;
use fk_model::config::SampleStorage;
use fk_synth::{
    Buses, Instrument, KeySwitch, LoopMode, OffMode, Region, Sample, Synth, SynthEvent,
    SynthSettings, Trigger, VelocityGain,
};

use crate::support::{SR, rising_crossings, rms, sine_values};

const BLOCK: usize = 128;

fn settings(max_voices: usize) -> SynthSettings {
    SynthSettings {
        sample_rate: SR,
        max_voices,
        groups: 2,
        max_block: BLOCK,
        steal_fade_ms: 2.0,
        release_tail_limit_ms: 10_000,
        stream_buffer_frames: 0,
        insert_channels: 0,
    }
}

/// A looping full-scale sine (period 100 frames, root 60) with an instant
/// attack and the given release; `edit` changes the region.
fn instrument(release: f32, edit: impl Fn(&mut Region)) -> Arc<Instrument> {
    let sample = Sample::from_i16(
        "sine",
        SR,
        1,
        &sine_values(100, 4800, 1.0),
        SampleStorage::F32,
    );
    let mut r = Region::new(0, 4800);
    r.loop_mode = LoopMode::Continuous;
    r.amp_env.release = release;
    edit(&mut r);
    Arc::new(Instrument {
        keyswitch: None,
        key_index: Vec::new(),
        name: "sine".into(),
        samples: vec![Arc::new(sample)],
        regions: vec![r],
    })
}

fn ready(max_voices: usize, inst: &Arc<Instrument>) -> Synth {
    let mut s = Synth::new(&settings(max_voices));
    for ch in 0..16 {
        s.set_instrument(0, ch, Some(inst.clone()));
    }
    s
}

fn on(s: &mut Synth, key: u8, vel: u8) {
    s.handle(0, &MidiMessage::NoteOn { ch: 0, key, vel });
}

fn off(s: &mut Synth, key: u8) {
    s.handle(0, &MidiMessage::NoteOff { ch: 0, key, vel: 0 });
}

fn cc(s: &mut Synth, cc: u8, value: u8) {
    s.handle(0, &MidiMessage::ControlChange { ch: 0, cc, value });
}

/// Renders `frames` frames; returns the left dry, reverb and chorus buses.
fn render_all(s: &mut Synth, frames: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut b = Buses::new(BLOCK);
    let (mut dry, mut rev, mut cho) = (Vec::new(), Vec::new(), Vec::new());
    let mut done = 0;
    while done < frames {
        let n = BLOCK.min(frames - done);
        b.clear(n);
        s.render(&mut b, 0, n);
        dry.extend_from_slice(&b.dry[0][..n]);
        rev.extend_from_slice(&b.reverb[0][..n]);
        cho.extend_from_slice(&b.chorus[0][..n]);
        done += n;
    }
    (dry, rev, cho)
}

fn render(s: &mut Synth, frames: usize) -> Vec<f32> {
    render_all(s, frames).0
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |a, v| a.max(v.abs()))
}

fn keys(s: &Synth) -> Vec<u8> {
    let mut k: Vec<u8> = s.sounding().map(|(_, _, key)| key).collect();
    k.sort_unstable();
    k
}

#[test]
fn note_on_sounds_and_note_off_releases() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    assert_eq!(peak(&render(&mut s, 480)), 0.0);
    on(&mut s, 60, 127);
    assert!(rms(&render(&mut s, 4800)) > 0.1);
    off(&mut s, 60);
    let tail = render(&mut s, 4800);
    assert_eq!(s.active_voices(), 0);
    assert_eq!(peak(&tail[3000..]), 0.0);
}

#[test]
fn layered_regions_all_play() {
    let inst = instrument(0.05, |_| {});
    let mut two = (*inst).clone();
    two.regions.push(two.regions[0].clone());
    let mut s = ready(16, &Arc::new(two));
    on(&mut s, 60, 100);
    assert_eq!(s.active_voices(), 2);
}

#[test]
fn velocity_outside_regions_is_silent() {
    let inst = instrument(0.05, |r| r.velocities = (1, 64));
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    assert_eq!(s.active_voices(), 0);
    s.set_instrument(0, 0, None);
    on(&mut s, 60, 10);
    assert_eq!(s.active_voices(), 0, "no instrument on the channel");
}

#[test]
fn r4_damper_holds_released_notes() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    render(&mut s, 9600);
    assert_eq!(s.active_voices(), 1);
    cc(&mut s, 64, 0);
    render(&mut s, 4800);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn r4_half_damper_lengthens_release() {
    let inst = instrument(0.1, |_| {});
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    cc(&mut s, 64, 32);
    off(&mut s, 60);
    render(&mut s, 20_000);
    assert_eq!(s.active_voices(), 1, "release × (1 + 8·32/64) = 0.5 s");
    render(&mut s, 6_000);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn r4_sostenuto_holds_only_keys_down_at_press() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    cc(&mut s, 66, 127);
    on(&mut s, 64, 100);
    off(&mut s, 60);
    off(&mut s, 64);
    render(&mut s, 4800);
    assert_eq!(keys(&s), vec![60]);
    cc(&mut s, 66, 0);
    render(&mut s, 4800);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn r4_soft_pedal_lowers_new_notes_3_db() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    on(&mut s, 60, 127);
    let loud = peak(&render(&mut s, 4800));
    off(&mut s, 60);
    render(&mut s, 4800);
    cc(&mut s, 67, 127);
    on(&mut s, 60, 127);
    let soft = peak(&render(&mut s, 4800));
    let db = 20.0 * (soft / loud).log10();
    assert!((db + 3.0).abs() < 0.05, "{db}");
}

#[test]
fn r4_damper_release_after_instrument_swap() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    let old = s.set_instrument(0, 0, Some(instrument(0.05, |_| {})));
    assert!(old.is_some());
    render(&mut s, 4800);
    assert_eq!(s.active_voices(), 1);
    cc(&mut s, 64, 0);
    render(&mut s, 4800);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn exclusive_class_chokes_same_class() {
    let inst = instrument(1.0, |r| {
        r.group = 1;
        r.off_by = 1;
    });
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    on(&mut s, 62, 100);
    render(&mut s, 200);
    assert_eq!(keys(&s), vec![62]);
    assert_eq!(s.active_voices(), 1);
}

#[test]
fn stealing_prefers_released_then_quietest_then_oldest() {
    let inst = instrument(1.0, |r| r.velocity_gain = VelocityGain::Track(1.0));
    let mut s = ready(4, &inst);
    for k in 60..64 {
        on(&mut s, k, 100);
    }
    off(&mut s, 62);
    render(&mut s, 128);
    on(&mut s, 64, 100);
    assert_eq!(keys(&s), vec![60, 61, 63, 64], "the released voice");

    let mut s = ready(4, &inst);
    for (k, v) in [(70, 127), (71, 10), (72, 127), (73, 127)] {
        on(&mut s, k, v);
    }
    render(&mut s, 128);
    on(&mut s, 74, 100);
    assert_eq!(keys(&s), vec![70, 72, 73, 74], "the quietest voice");

    let mut s = ready(4, &inst);
    for k in 80..84 {
        on(&mut s, k, 100);
    }
    on(&mut s, 84, 100);
    assert_eq!(keys(&s), vec![81, 82, 83, 84], "the oldest voice");
}

/// The largest second difference: a cut shows as a spike.
fn max_curvature(x: &[f32]) -> f32 {
    x.windows(3)
        .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
        .fold(0.0, f32::max)
}

fn dense_passage(fade_ms: f32) -> f32 {
    let inst = instrument(1.0, |_| {});
    let mut st = settings(8);
    st.steal_fade_ms = fade_ms;
    let mut s = Synth::new(&st);
    s.set_instrument(0, 0, Some(inst));
    let mut out = Vec::new();
    for _ in 0..64 {
        on(&mut s, 60, 127);
        // 8 notes later a voice is stolen 8·128 frames in: phase 24/100,
        // near its peak, where a cut is loudest.
        out.extend(render(&mut s, 128));
    }
    max_curvature(&out)
}

#[test]
fn stealing_does_not_click() {
    let smooth = dense_passage(2.0);
    let cut = dense_passage(0.0);
    assert!(cut > 0.2, "the detector sees a cut: {cut}");
    assert!(smooth < 0.1, "{smooth}");
}

#[test]
fn release_tail_limit_ends_long_tails() {
    let inst = instrument(30.0, |_| {});
    let mut st = settings(16);
    st.release_tail_limit_ms = 100;
    let mut s = Synth::new(&st);
    s.set_instrument(0, 0, Some(inst));
    on(&mut s, 60, 100);
    off(&mut s, 60);
    render(&mut s, 9600);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn all_sound_off_fades_the_channel() {
    let inst = instrument(5.0, |_| {});
    let mut s = ready(16, &inst);
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    on(&mut s, 64, 100);
    off(&mut s, 64);
    s.handle(
        0,
        &MidiMessage::NoteOn {
            ch: 1,
            key: 60,
            vel: 100,
        },
    );
    cc(&mut s, 120, 0);
    render(&mut s, 200);
    assert_eq!(s.active_voices(), 1, "only channel 2 keeps sounding");
}

#[test]
fn group_gain_scales_output() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    on(&mut s, 60, 127);
    let full = peak(&render(&mut s, 4800));
    s.set_group_gain(0, 0.5);
    let half = peak(&render(&mut s, 4800));
    assert!((half / full - 0.5).abs() < 1e-3);
}

#[test]
fn channel_gain_scales_the_output() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    on(&mut s, 60, 127);
    let full = peak(&render(&mut s, 4800));
    s.set_channel_gain(0, 0, 0.25);
    let quarter = peak(&render(&mut s, 4800));
    assert!((quarter / full - 0.25).abs() < 1e-3);
    // Another channel is unaffected, and bad values silence.
    s.set_channel_gain(0, 1, 0.0);
    s.set_channel_gain(0, 0, f32::NAN);
    assert_eq!(peak(&render(&mut s, 480)), 0.0);
}

#[test]
fn sends_follow_cc91_cc93() {
    let inst = instrument(0.05, |_| {});
    let mut s = ready(16, &inst);
    cc(&mut s, 91, 127);
    cc(&mut s, 93, 0);
    on(&mut s, 60, 127);
    let (dry, rev, cho) = render_all(&mut s, 4800);
    assert!((peak(&rev) - peak(&dry)).abs() < 1e-4);
    assert_eq!(peak(&cho), 0.0);
}

#[test]
fn swapped_instrument_is_retired_not_dropped() {
    let inst = instrument(0.05, |_| {});
    let mut s = Synth::new(&settings(16));
    s.set_instrument(0, 0, Some(inst.clone()));
    on(&mut s, 60, 100);
    let old = s.set_instrument(0, 0, None).unwrap();
    assert!(Arc::ptr_eq(&old, &inst));
    drop(old);
    off(&mut s, 60);
    render(&mut s, 4800);
    let retired: Vec<_> = s.drain_retired().collect();
    assert!(retired.iter().any(|r| Arc::ptr_eq(r, &inst)));
    drop(retired);
    assert_eq!(Arc::strong_count(&inst), 1, "only the test holds it now");
}

#[test]
fn program_change_is_reported() {
    let mut s = Synth::new(&settings(16));
    s.handle(
        1,
        &MidiMessage::ControlChange {
            ch: 9,
            cc: 0,
            value: 127,
        },
    );
    let e = s.handle(1, &MidiMessage::ProgramChange { ch: 9, program: 16 });
    assert_eq!(
        e,
        Some(SynthEvent::ProgramChange {
            group: 1,
            channel: 9,
            bank: 127 * 128,
            program: 16
        })
    );
    assert_eq!(s.channel(1, 9).map(|c| c.program()), Some(16));
    assert!(
        s.handle(5, &MidiMessage::ProgramChange { ch: 0, program: 1 })
            .is_none(),
        "no such group"
    );
}

#[test]
fn render_handle_and_swap_do_not_allocate() {
    let inst = instrument(0.05, |_| {});
    let other = instrument(0.2, |r| {
        r.group = 3;
        r.off_by = 3;
    });
    let mut s = ready(8, &inst);
    let mut b = Buses::new(BLOCK);
    let mut spare = Some(other);
    assert_no_alloc(|| {
        for i in 0..400u32 {
            let key = 40 + (i % 40) as u8;
            s.handle(
                0,
                &MidiMessage::NoteOn {
                    ch: (i % 3) as u8,
                    key,
                    vel: 100,
                },
            );
            if i % 3 == 0 {
                s.handle(0, &MidiMessage::NoteOff { ch: 0, key, vel: 0 });
            }
            if i == 100 {
                spare = s.set_instrument(0, 1, spare.take());
            }
            if i % 50 == 0 {
                s.handle(
                    0,
                    &MidiMessage::ControlChange {
                        ch: 0,
                        cc: 64,
                        value: if i % 100 == 0 { 127 } else { 0 },
                    },
                );
            }
            b.clear(BLOCK);
            s.render(&mut b, 0, BLOCK);
        }
    });
    s.drain_retired().for_each(drop);
}

#[test]
fn chord_in_a_full_pool_keeps_its_notes() {
    let inst = instrument(1.0, |r| r.amp_env.attack = 0.01);
    let mut s = ready(4, &inst);
    for k in [41, 42, 43] {
        on(&mut s, k, 100);
    }
    render(&mut s, 4800);
    for k in [60, 64, 67] {
        on(&mut s, k, 100);
    }
    let k = keys(&s);
    assert!([60, 64, 67].iter().all(|n| k.contains(n)), "{k:?}");
}

#[test]
fn exclusive_class_spares_the_notes_own_layers() {
    let inst = instrument(1.0, |r| {
        r.group = 1;
        r.off_by = 1;
    });
    let mut two = (*inst).clone();
    two.regions.push(two.regions[0].clone());
    let mut s = ready(16, &Arc::new(two));
    on(&mut s, 42, 100);
    render(&mut s, 400);
    assert_eq!(s.active_voices(), 2);
    on(&mut s, 46, 100);
    render(&mut s, 400);
    assert_eq!(keys(&s), vec![46, 46]);
}

#[test]
fn pedal_held_time_does_not_count_toward_the_tail_limit() {
    let inst = instrument(1.0, |_| {});
    let mut st = settings(16);
    st.release_tail_limit_ms = 100;
    let mut s = Synth::new(&st);
    s.set_instrument(0, 0, Some(inst));
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    render(&mut s, 9600);
    cc(&mut s, 64, 0);
    render(&mut s, 960);
    assert_eq!(s.active_voices(), 1, "the 1 s release plays after pedal-up");
}

#[test]
fn stealing_a_whole_pool_at_once_does_not_click() {
    // Eight held notes at their peak, then eight new ones at once: with a
    // pool of 8 every old voice is stolen in the same instant. Measured
    // against the same passage in a pool where nothing is stolen.
    let passage = |pool: usize| {
        let inst = instrument(0.002, |_| {});
        let mut s = ready(pool, &inst);
        for k in 0..8 {
            on(&mut s, 60 + k, 127);
        }
        let mut out = render(&mut s, 4825);
        for k in 0..8 {
            off(&mut s, 60 + k);
            on(&mut s, 70 + k, 127);
        }
        out.extend(render(&mut s, 960));
        max_curvature(&out[4000..])
    };
    let stolen = passage(8);
    let free = passage(16);
    assert!(stolen < free * 1.2, "{stolen} vs {free}");
}

#[test]
fn retired_instruments_are_listed_once() {
    let inst = instrument(0.01, |_| {});
    let mut s = Synth::new(&settings(16));
    s.set_instrument(0, 0, Some(inst.clone()));
    for k in 60..66 {
        on(&mut s, k, 100);
    }
    drop(s.set_instrument(0, 0, None));
    for k in 60..66 {
        off(&mut s, k);
    }
    render(&mut s, 4800);
    let retired: Vec<_> = s.drain_retired().collect();
    assert_eq!(retired.len(), 1);
}

/// An instrument of one looping sine with one region per `edit`.
fn layered(edits: &[&dyn Fn(&mut Region)]) -> Arc<Instrument> {
    let base = instrument(0.05, |_| {});
    let mut inst = (*base).clone();
    inst.regions = edits
        .iter()
        .map(|e| {
            let mut r = base.regions[0].clone();
            e(&mut r);
            r
        })
        .collect();
    Arc::new(inst)
}

fn regions_playing(s: &Synth) -> Vec<usize> {
    let mut r: Vec<usize> = s.sounding_regions().map(|(_, region)| region).collect();
    r.sort_unstable();
    r
}

#[test]
fn off_by_fades_the_other_group() {
    let inst = layered(&[
        &|r| {
            r.keys = (0, 59);
            r.group = 1;
            r.off_by = 2;
        },
        &|r| {
            r.keys = (60, 127);
            r.group = 2;
        },
    ]);
    let mut s = ready(16, &inst);
    on(&mut s, 40, 100);
    on(&mut s, 41, 100);
    render(&mut s, 200);
    assert_eq!(keys(&s), vec![40, 41], "group 1 does not stop group 1");
    on(&mut s, 70, 100);
    render(&mut s, 200);
    assert_eq!(keys(&s), vec![70], "group 2 stops what is off by 2");
}

#[test]
fn release_region_plays_on_note_off() {
    let inst = layered(&[&|_| {}, &|r| {
        r.trigger = Trigger::Release;
        r.loop_mode = LoopMode::NoLoop;
    }]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 90);
    render(&mut s, 200);
    assert_eq!(regions_playing(&s), vec![0], "the release region waits");
    off(&mut s, 60);
    assert!(
        regions_playing(&s).contains(&1),
        "the release region starts"
    );
}

#[test]
fn rt_decay_lowers_late_release_samples() {
    let inst = layered(&[&|r| r.keys = (0, 0), &|r| {
        r.trigger = Trigger::Release;
        r.rt_decay_db = 6.0;
    }]);
    let level_after = |held: usize| {
        let mut s = ready(16, &inst);
        on(&mut s, 60, 127);
        render(&mut s, held);
        off(&mut s, 60);
        peak(&render(&mut s, 480))
    };
    let db = 20.0 * (level_after(SR as usize) / level_after(1)).log10();
    assert!((db + 6.0).abs() < 0.3, "{db}");
}

#[test]
fn release_trigger_needs_a_note_on() {
    let inst = layered(&[&|_| {}, &|r| r.trigger = Trigger::Release]);
    let mut s = ready(16, &inst);
    off(&mut s, 60);
    assert_eq!(s.active_voices(), 0, "no note-on, no release sample");
    on(&mut s, 61, 100);
    s.set_instrument(0, 0, Some(instrument(0.05, |_| {})));
    off(&mut s, 61);
    render(&mut s, 4800);
    assert_eq!(
        s.active_voices(),
        0,
        "the new instrument has no release region; nothing stuck"
    );
    s.set_instrument(0, 0, Some(inst.clone()));
    cc(&mut s, 64, 127);
    on(&mut s, 62, 100);
    off(&mut s, 62);
    off(&mut s, 62);
    assert_eq!(regions_playing(&s), vec![0], "the damper keeps it waiting");
    cc(&mut s, 64, 0);
    assert_eq!(
        s.sounding_regions().filter(|(_, r)| *r == 1).count(),
        1,
        "one release sample per note-on"
    );
    render(&mut s, 48_000);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn round_robin_cycles_positions() {
    let inst = layered(&[&|r| r.seq = (3, 1), &|r| r.seq = (3, 2), &|r| {
        r.seq = (3, 3)
    }]);
    let mut s = ready(16, &inst);
    let mut seen = Vec::new();
    for _ in 0..4 {
        on(&mut s, 60, 100);
        seen.push(regions_playing(&s));
        off(&mut s, 60);
        render(&mut s, 4800);
    }
    assert_eq!(seen, vec![vec![0], vec![1], vec![2], vec![0]]);
}

#[test]
fn random_ranges_split_note_ons() {
    let inst = layered(&[&|r| r.rand = (0.0, 0.5), &|r| r.rand = (0.5, 1.0)]);
    let mut s = ready(16, &inst);
    let mut counts = [0usize; 2];
    for _ in 0..1000 {
        on(&mut s, 60, 100);
        let playing = regions_playing(&s);
        assert_eq!(playing.len(), 1, "exactly one per note-on");
        counts[playing[0]] += 1;
        s.handle(
            0,
            &MidiMessage::ControlChange {
                ch: 0,
                cc: 120,
                value: 0,
            },
        );
        render(&mut s, 200);
    }
    assert!(
        counts.iter().all(|&c| (400..=600).contains(&c)),
        "{counts:?}"
    );
}

#[test]
fn keyswitch_selects_regions() {
    let mut inst = (*layered(&[
        &|r| {
            r.keys = (36, 127);
            r.sw_last = Some(24);
        },
        &|r| {
            r.keys = (36, 127);
            r.sw_last = Some(25);
        },
    ]))
    .clone();
    inst.keyswitch = Some(KeySwitch {
        lo: 24,
        hi: 26,
        default: Some(24),
    });
    let inst = Arc::new(inst);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    assert_eq!(regions_playing(&s), vec![0], "the default switch");
    off(&mut s, 60);
    render(&mut s, 4800);
    on(&mut s, 25, 100);
    assert_eq!(s.active_voices(), 0, "a switch key is silent");
    off(&mut s, 25);
    on(&mut s, 60, 100);
    assert_eq!(regions_playing(&s), vec![1]);
    off(&mut s, 60);
    render(&mut s, 4800);
    s.set_instrument(0, 0, Some(inst.clone()));
    on(&mut s, 60, 100);
    assert_eq!(
        regions_playing(&s),
        vec![0],
        "a new instrument starts at its default"
    );
}

#[test]
fn one_shot_survives_note_off_and_damper() {
    let inst = layered(&[&|r| r.loop_mode = LoopMode::OneShot]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    render(&mut s, 2000);
    assert_eq!(s.active_voices(), 1, "plays on after note-off");
    cc(&mut s, 64, 127);
    cc(&mut s, 64, 0);
    render(&mut s, 2000);
    assert_eq!(s.active_voices(), 1, "and after the damper");
    render(&mut s, 2000);
    assert_eq!(s.active_voices(), 0, "ends at the sample end");
}

#[test]
fn sfz_behaviours_do_not_allocate() {
    let mut inst = (*layered(&[
        &|r| {
            r.seq = (2, 1);
            r.group = 1;
            r.off_by = 1;
        },
        &|r| r.seq = (2, 2),
        &|r| r.trigger = Trigger::Release,
        &|r| r.rand = (0.0, 0.3),
        &|r| r.sw_last = Some(24),
        &|r| r.loop_mode = LoopMode::OneShot,
    ]))
    .clone();
    inst.keyswitch = Some(KeySwitch {
        lo: 24,
        hi: 25,
        default: None,
    });
    let inst = Arc::new(inst);
    let mut s = ready(8, &inst);
    let mut b = Buses::new(BLOCK);
    assert_no_alloc(|| {
        for i in 0..300u32 {
            let key = 24 + (i % 50) as u8;
            s.handle(
                0,
                &MidiMessage::NoteOn {
                    ch: 0,
                    key,
                    vel: 100,
                },
            );
            s.handle(
                0,
                &MidiMessage::NoteOff {
                    ch: 0,
                    key: key.wrapping_sub(3),
                    vel: 0,
                },
            );
            b.clear(BLOCK);
            s.render(&mut b, 0, BLOCK);
        }
    });
    s.drain_retired().for_each(drop);
}

#[test]
fn release_samples_do_not_cross_a_swap_or_sound_off() {
    let inst = layered(&[&|_| {}, &|r| r.trigger = Trigger::Release]);
    let other = layered(&[&|_| {}, &|r| r.trigger = Trigger::Release]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    s.set_instrument(0, 0, Some(other.clone()));
    off(&mut s, 60);
    assert!(
        !regions_playing(&s).contains(&1),
        "a held note does not fire the new sound's release"
    );
    on(&mut s, 62, 100);
    s.set_instrument(0, 0, Some(other.clone()));
    off(&mut s, 62);
    assert!(
        regions_playing(&s).contains(&1),
        "setting the same instrument keeps the note"
    );
    on(&mut s, 64, 100);
    cc(&mut s, 120, 0);
    render(&mut s, 4800);
    off(&mut s, 64);
    assert_eq!(s.active_voices(), 0, "no release after all-sound-off");
}

#[test]
fn one_note_starts_at_most_max_voices_layers() {
    let same = |_: &mut Region| {};
    let inst = layered(&[&same as &dyn Fn(&mut Region); 50]);
    let mut s = ready(8, &inst);
    on(&mut s, 60, 100);
    assert_eq!(
        regions_playing(&s),
        (0..8).collect::<Vec<_>>(),
        "the first layers, none stolen"
    );
}

/// Retires `n` distinct instruments: each is swapped out while a note
/// sounds, and the note then ends.
fn retire_n(s: &mut Synth, n: usize) -> Vec<Arc<Instrument>> {
    let all: Vec<_> = (0..n).map(|_| instrument(0.001, |_| {})).collect();
    for (ch, inst) in all.iter().enumerate() {
        let ch = ch as u8;
        s.set_instrument(0, ch, Some(inst.clone()));
        s.handle(
            0,
            &MidiMessage::NoteOn {
                ch,
                key: 60,
                vel: 100,
            },
        );
        drop(s.set_instrument(0, ch, None));
        s.handle(
            0,
            &MidiMessage::NoteOff {
                ch,
                key: 60,
                vel: 0,
            },
        );
    }
    render(s, 4800);
    all
}

#[test]
fn retire_into_stops_when_refused() {
    let mut s = Synth::new(&settings(16));
    let all = retire_n(&mut s, 3);
    let mut out = Vec::new();
    s.retire_into(&mut |a| {
        if out.is_empty() {
            out.push(a);
            Ok(())
        } else {
            Err(a)
        }
    });
    assert_eq!(out.len(), 1);
    let mut rest = Vec::new();
    s.retire_into(&mut |a| {
        rest.push(a);
        Ok(())
    });
    assert_eq!(rest.len(), 2);
    out.extend(rest);
    for inst in &all {
        assert!(out.iter().any(|o| Arc::ptr_eq(o, inst)));
    }
    assert_eq!(s.retire_overflows(), 0);
}

#[test]
fn retire_overflow_is_counted() {
    // 1 voice + 1 fade + 2 groups · 16 channels = 34 slots: 48 retired
    // instruments without a hand-off overflow it.
    let mut s = Synth::new(&settings(1));
    let rounds: Vec<_> = (0..3).map(|_| retire_n(&mut s, 16)).collect();
    assert!(s.retire_overflows() > 0);
    let mut out = Vec::new();
    s.retire_into(&mut |a| {
        out.push(a);
        Ok(())
    });
    assert_eq!(out.len() as u64 + s.retire_overflows(), 48);
    drop(rounds);
}

#[test]
fn kept_instrument_leaves_with_the_next_hand_off() {
    let mut s = Synth::new(&settings(4));
    let inst = instrument(0.01, |_| {});
    s.keep(inst.clone());
    let mut out = Vec::new();
    s.retire_into(&mut |a| {
        out.push(a);
        Ok(())
    });
    assert_eq!(out.len(), 1);
    assert!(Arc::ptr_eq(&out[0], &inst));
}

#[test]
fn shift_moves_pitch_without_restart() {
    let inst = instrument(0.01, |_| {});
    let mut s = ready(4, &inst);
    on(&mut s, 60, 100);
    let before = render(&mut s, 4800);
    s.shift_note(0, 0, 60, 67);
    let after = render(&mut s, 4800);
    assert_eq!(keys(&s), vec![67]);
    assert_eq!(s.active_voices(), 1);
    let ratio = crate::support::rising_crossings(&after) as f32
        / crate::support::rising_crossings(&before) as f32;
    assert!((ratio - 1.498).abs() < 0.03, "ratio {ratio}");
    // No new attack: the wave runs on across the shift.
    let joined: Vec<f32> = before[4700..]
        .iter()
        .chain(&after[..100])
        .copied()
        .collect();
    assert!(crate::support::max_step(&joined) < 0.15);
}

#[test]
fn shifted_note_ends_by_its_new_key() {
    let inst = instrument(0.001, |_| {});
    let mut s = ready(4, &inst);
    on(&mut s, 60, 100);
    render(&mut s, 256);
    s.shift_note(0, 0, 60, 67);
    off(&mut s, 60);
    render(&mut s, 2400);
    assert_eq!(keys(&s), vec![67], "the old key no longer ends it");
    off(&mut s, 67);
    render(&mut s, 2400);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn first_plays_only_without_other_keys() {
    let inst = layered(&[&|r| r.trigger = Trigger::First, &|r| {
        r.trigger = Trigger::Legato
    }]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    assert_eq!(regions_playing(&s), vec![0]);
    on(&mut s, 62, 100);
    assert_eq!(
        regions_playing(&s),
        vec![0, 1],
        "62 plays the legato region"
    );
    assert_eq!(s.active_voices(), 2, "62 did not play the first region");
}

#[test]
fn legato_needs_another_key_down() {
    let inst = layered(&[&|r| r.trigger = Trigger::First, &|r| {
        r.trigger = Trigger::Legato
    }]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    on(&mut s, 62, 100);
    off(&mut s, 60);
    off(&mut s, 62);
    render(&mut s, 4800);
    on(&mut s, 64, 100);
    assert_eq!(regions_playing(&s), vec![0], "no key down: first again");
}

#[test]
fn cc_ranges_gate_regions_at_note_on() {
    let inst = layered(&[&|r| r.cc_ranges = vec![(64, 0, 63)], &|r| {
        r.cc_ranges = vec![(64, 64, 127)]
    }]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    assert_eq!(regions_playing(&s), vec![0]);
    off(&mut s, 60);
    render(&mut s, 4800);
    cc(&mut s, 64, 127);
    on(&mut s, 61, 100);
    assert_eq!(regions_playing(&s), vec![1]);
}

#[test]
fn cc_ranges_gate_release_regions_when_they_fire() {
    let inst = layered(&[
        &|r| r.keys = (0, 0),
        &|r| {
            r.trigger = Trigger::Release;
            r.cc_ranges = vec![(64, 0, 63)];
        },
        &|r| {
            r.trigger = Trigger::Release;
            r.cc_ranges = vec![(64, 64, 127)];
        },
    ]);
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    assert_eq!(regions_playing(&s), vec![1]);
}

#[test]
fn crossfade_scales_the_voice() {
    let inst = instrument(0.05, |r| {
        r.velocity_gain = VelocityGain::Track(0.0);
        r.xf.vel_in = (0, 127);
        r.xf.vel_power = false;
    });
    let level = |vel: u8| {
        let mut s = ready(16, &inst);
        on(&mut s, 60, vel);
        peak(&render(&mut s, 480))
    };
    let ratio = level(127) / level(64);
    assert!((ratio / (127.0 / 64.0) - 1.0).abs() < 0.02, "{ratio}");
}

#[test]
fn amp_keytrack_changes_gain_per_key() {
    let inst = instrument(0.05, |r| {
        r.amp_keytrack_db = -6.0;
        r.amp_keycenter = 60;
    });
    let level = |key: u8| {
        let mut s = ready(16, &inst);
        on(&mut s, key, 127);
        rms(&render(&mut s, 4800))
    };
    let db = 20.0 * (level(61) / level(60)).log10();
    assert!((db + 6.0).abs() < 0.3, "{db}");
}

#[test]
fn pitch_veltrack_raises_pitch_with_velocity() {
    let inst = instrument(0.05, |r| {
        r.velocity_gain = VelocityGain::Track(0.0);
        r.pitch_veltrack_cents = 1200.0;
    });
    let crossings = |vel: u8| {
        let mut s = ready(16, &inst);
        on(&mut s, 60, vel);
        rising_crossings(&render(&mut s, 48_000)) as f32
    };
    let ratio = crossings(127) / crossings(1);
    let want = 2.0 * 2f32.powf(-1200.0 / 127.0 / 1200.0);
    assert!((ratio / want - 1.0).abs() < 0.02, "{ratio} vs {want}");
}

/// Region 0 plays the note (key 60 and up), region 1 is its release
/// sample.
fn with_release(edit: impl Fn(&mut Region)) -> Arc<Instrument> {
    let base = instrument(0.05, |_| {});
    let mut inst = (*base).clone();
    let mut rel = base.regions[0].clone();
    rel.trigger = Trigger::Release;
    rel.loop_mode = LoopMode::NoLoop;
    edit(&mut rel);
    inst.regions.push(rel);
    Arc::new(inst)
}

fn release_voices(s: &Synth) -> usize {
    s.sounding_regions().filter(|(_, r)| *r == 1).count()
}

#[test]
fn release_regions_wait_for_the_damper() {
    let mut s = ready(16, &with_release(|_| {}));
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    assert_eq!(release_voices(&s), 0, "the damper holds the release sample");
    cc(&mut s, 64, 0);
    assert_eq!(release_voices(&s), 1);
}

#[test]
fn held_keys_start_no_release_when_the_damper_lifts() {
    let mut s = ready(16, &with_release(|_| {}));
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    on(&mut s, 62, 100);
    off(&mut s, 60);
    cc(&mut s, 64, 0);
    let keys: Vec<u8> = s
        .sounding()
        .zip(s.sounding_regions())
        .filter(|(_, (_, r))| *r == 1)
        .map(|((_, _, k), _)| k)
        .collect();
    assert_eq!(keys, vec![60]);
}

#[test]
fn restruck_key_drops_the_earlier_release() {
    let mut s = ready(16, &with_release(|_| {}));
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    on(&mut s, 60, 100);
    cc(&mut s, 64, 0);
    assert_eq!(release_voices(&s), 0, "the key is down again");
    off(&mut s, 60);
    assert_eq!(release_voices(&s), 1, "one release for the last strike");
}

#[test]
fn rt_decay_counts_from_the_key_release() {
    // The attack region sounds on key 0 only: the peak is the release
    // sample's.
    let base = with_release(|r| r.rt_decay_db = 6.0);
    let mut inst = (*base).clone();
    inst.regions[0].keys = (0, 0);
    let inst = Arc::new(inst);
    let level = |pedal: bool| {
        let mut s = ready(16, &inst);
        if pedal {
            cc(&mut s, 64, 127);
        }
        on(&mut s, 60, 127);
        render(&mut s, 480);
        off(&mut s, 60);
        if pedal {
            render(&mut s, SR as usize);
            cc(&mut s, 64, 0);
        }
        peak(&render(&mut s, 480))
    };
    let db = 20.0 * (level(true) / level(false)).log10();
    assert!(db.abs() < 0.3, "{db} dB");
}

#[test]
fn polyphony_limits_a_group() {
    let inst = instrument(0.05, |r| {
        r.group = 1;
        r.polyphony = Some(1);
    });
    let mut s = ready(16, &inst);
    on(&mut s, 60, 100);
    on(&mut s, 62, 100);
    on(&mut s, 64, 100);
    render(&mut s, 200);
    assert_eq!(keys(&s), vec![64]);
}

#[test]
fn note_polyphony_limits_one_key() {
    let inst = instrument(0.05, |r| {
        r.loop_mode = LoopMode::OneShot;
        r.note_polyphony = Some(1);
    });
    let mut s = ready(16, &inst);
    for _ in 0..3 {
        on(&mut s, 60, 100);
        render(&mut s, 10);
    }
    on(&mut s, 62, 100);
    render(&mut s, 200);
    assert_eq!(keys(&s), vec![60, 62], "one voice of 60 left, 62 untouched");
}

/// Region 0 (keys up to 69) is turned off by group 2, which region 1
/// (keys 70 and up) belongs to.
fn choked(edit: impl Fn(&mut Region)) -> Arc<Instrument> {
    layered(&[
        &|r| {
            r.keys = (0, 69);
            r.off_by = 2;
            r.amp_env.release = 0.5;
            edit(r);
        },
        &|r| {
            r.keys = (70, 127);
            r.group = 2;
        },
    ])
}

#[test]
fn off_mode_normal_releases_with_the_region_release() {
    let mut s = ready(16, &choked(|r| r.off_mode = OffMode::Normal));
    on(&mut s, 60, 100);
    on(&mut s, 70, 100);
    render(&mut s, 2400);
    assert_eq!(keys(&s), vec![60, 70], "60 releases over 0.5 s");
    let mut fast = ready(16, &choked(|_| {}));
    on(&mut fast, 60, 100);
    on(&mut fast, 70, 100);
    render(&mut fast, 2400);
    assert_eq!(keys(&fast), vec![70], "fast mode fades at once");
}

#[test]
fn off_time_sets_the_choke_time() {
    let mut s = ready(
        16,
        &choked(|r| {
            r.off_mode = OffMode::Normal;
            r.off_time = Some(0.01);
        }),
    );
    on(&mut s, 60, 100);
    on(&mut s, 70, 100);
    render(&mut s, 240);
    assert_eq!(keys(&s), vec![60, 70], "not cut at once");
    render(&mut s, 1200);
    assert_eq!(keys(&s), vec![70]);
}

#[test]
fn a_new_instrument_drops_waiting_releases() {
    let inst = with_release(|_| {});
    let mut s = ready(16, &inst);
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    let other = with_release(|_| {});
    s.set_instrument(0, 0, Some(other));
    cc(&mut s, 64, 0);
    assert_eq!(
        release_voices(&s),
        0,
        "the waiting release was the old sound's"
    );
}

#[test]
fn off_time_chokes_a_voice_already_released() {
    let mut s = ready(
        16,
        &choked(|r| {
            r.amp_env.release = 2.0;
            r.off_time = Some(0.05);
        }),
    );
    on(&mut s, 60, 100);
    render(&mut s, 100);
    off(&mut s, 60);
    on(&mut s, 70, 100);
    render(&mut s, 4800);
    assert_eq!(keys(&s), vec![70], "the open hat stops within off_time");
}

#[test]
fn off_time_zero_fades_instead_of_cutting() {
    let mut s = ready(
        16,
        &choked(|r| {
            r.amp_env.release = 0.0;
            r.off_time = Some(0.0);
        }),
    );
    on(&mut s, 60, 100);
    render(&mut s, 100);
    on(&mut s, 70, 100);
    assert_eq!(s.active_voices(), 2, "60 fades out, it is not cut");
    render(&mut s, 480);
    assert_eq!(s.active_voices(), 1);
}

#[test]
fn damper_gated_releases_fire_at_note_off() {
    let inst = layered(&[
        &|r| r.keys = (0, 0),
        &|r| {
            r.trigger = Trigger::Release;
            r.loop_mode = LoopMode::NoLoop;
            r.cc_ranges = vec![(64, 64, 127)];
        },
        &|r| {
            r.trigger = Trigger::Release;
            r.loop_mode = LoopMode::NoLoop;
            r.cc_ranges = vec![(64, 0, 63)];
        },
        &|r| {
            r.trigger = Trigger::Release;
            r.loop_mode = LoopMode::NoLoop;
        },
    ]);
    let mut s = ready(16, &inst);
    cc(&mut s, 64, 127);
    on(&mut s, 60, 100);
    off(&mut s, 60);
    assert_eq!(
        regions_playing(&s),
        vec![1],
        "the pedal-down set plays at key-up"
    );
    cc(&mut s, 64, 0);
    assert_eq!(
        regions_playing(&s),
        vec![1, 3],
        "the ungated release waited; the pedal-up set does not stack at the lift"
    );
}

mod inserts {
    use super::*;
    use fk_model::insert::{InsertKind, InsertSettings};

    fn with_inserts(n: usize, inst: &Arc<Instrument>) -> Synth {
        let mut s = Synth::new(&SynthSettings {
            insert_channels: n,
            ..settings(16)
        });
        for ch in 0..16 {
            s.set_instrument(0, ch, Some(inst.clone()));
        }
        s
    }

    fn note(s: &mut Synth, ch: u8, key: u8) {
        s.handle(0, &MidiMessage::NoteOn { ch, key, vel: 100 });
    }

    fn render_both(s: &mut Synth, frames: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut b = Buses::new(BLOCK);
        let mut dry = vec![0.0; frames];
        let mut rev = vec![0.0; frames];
        let mut cho = vec![0.0; frames];
        assert_no_alloc(|| {
            let mut done = 0;
            while done < frames {
                let n = BLOCK.min(frames - done);
                b.clear(n);
                s.render(&mut b, 0, n);
                dry[done..done + n].copy_from_slice(&b.dry[0][..n]);
                rev[done..done + n].copy_from_slice(&b.reverb[0][..n]);
                cho[done..done + n].copy_from_slice(&b.chorus[0][..n]);
                done += n;
            }
        });
        (dry, rev, cho)
    }

    #[test]
    fn no_insert_renders_as_before() {
        let inst = instrument(0.05, |_| {});
        let mut a = with_inserts(4, &inst);
        let mut b = with_inserts(0, &inst);
        for s in [&mut a, &mut b] {
            note(s, 0, 60);
            note(s, 5, 64);
        }
        assert_eq!(render_both(&mut a, 4800), render_both(&mut b, 4800));
    }

    #[test]
    fn an_insert_changes_only_its_channel() {
        let inst = instrument(0.05, |_| {});
        let dist = InsertSettings::for_kind(InsertKind::Distortion);
        let mut a = with_inserts(4, &inst);
        let mut b = with_inserts(0, &inst);
        a.set_insert(0, &dist);
        note(&mut a, 1, 60);
        note(&mut b, 1, 60);
        assert_eq!(render_both(&mut a, 4800), render_both(&mut b, 4800));
        let mut a = with_inserts(4, &inst);
        let mut b = with_inserts(0, &inst);
        a.set_insert(0, &dist);
        note(&mut a, 0, 60);
        note(&mut b, 0, 60);
        assert_ne!(render_both(&mut a, 4800).0, render_both(&mut b, 4800).0);
    }

    #[test]
    fn insert_sends_follow_the_channel_levels() {
        let inst = instrument(0.05, |_| {});
        let mut delay = InsertSettings::for_kind(InsertKind::Delay);
        delay.mix = 1.0;
        for (level, wet) in [(0u8, false), (127, true)] {
            let mut s = with_inserts(4, &inst);
            s.set_insert(0, &delay);
            s.handle(
                0,
                &MidiMessage::ControlChange {
                    ch: 0,
                    cc: 91,
                    value: level,
                },
            );
            note(&mut s, 0, 60);
            let (dry, rev, _) = render_both(&mut s, 48_000);
            assert!(peak(&dry) > 0.01);
            assert_eq!(peak(&rev) > 0.0, wet, "CC91 {level}");
        }
    }

    #[test]
    fn the_mod_wheel_speeds_up_the_rotary() {
        let inst = instrument(0.05, |_| {});
        let rotary = InsertSettings::for_kind(InsertKind::Rotary);
        let mut out = Vec::new();
        for wheel in [0u8, 127] {
            let mut s = with_inserts(4, &inst);
            s.set_insert(0, &rotary);
            s.handle(
                0,
                &MidiMessage::ControlChange {
                    ch: 0,
                    cc: 1,
                    value: wheel,
                },
            );
            note(&mut s, 0, 72);
            out.push(render_both(&mut s, 48_000).0);
        }
        assert_ne!(out[0], out[1]);
        // The shared toggle does the same as the wheel.
        let mut s = with_inserts(4, &inst);
        s.set_insert(0, &rotary);
        s.set_rotary_fast(true);
        note(&mut s, 0, 72);
        let toggled = render_both(&mut s, 48_000).0;
        assert_ne!(toggled, out[0]);
    }

    #[test]
    fn sound_off_silences_the_insert_tail() {
        let inst = instrument(0.05, |_| {});
        let mut s = with_inserts(4, &inst);
        let mut delay = InsertSettings::for_kind(InsertKind::Delay);
        delay.params[1] = 1.0;
        s.set_insert(0, &delay);
        note(&mut s, 0, 60);
        render_both(&mut s, 24_000);
        s.handle(
            0,
            &MidiMessage::ControlChange {
                ch: 0,
                cc: 120,
                value: 0,
            },
        );
        let (dry, _, _) = render_both(&mut s, 24_000);
        assert!(
            dry[4800..].iter().all(|x| *x == 0.0),
            "{}",
            peak(&dry[4800..])
        );
    }
}

fn with_inserts(n: usize) -> SynthSettings {
    SynthSettings {
        insert_channels: n,
        ..settings(8)
    }
}

fn block_rms(s: &mut Synth, blocks: usize) -> f32 {
    let mut buses = Buses::new(BLOCK);
    let mut all = Vec::new();
    for _ in 0..blocks {
        buses.clear(BLOCK);
        s.render(&mut buses, 0, BLOCK);
        all.extend_from_slice(&buses.dry[0][..BLOCK]);
    }
    rms(&all)
}

#[test]
fn r59_a_channel_playing_the_organ_takes_its_notes_from_the_sampler() {
    let inst = instrument(0.0, |_| {});
    let mut s = Synth::new(&with_inserts(4));
    s.set_instrument(0, 1, Some(inst));
    s.set_organ(1, Some(&fk_model::organ::OrganSettings::default()));
    s.handle(
        0,
        &MidiMessage::NoteOn {
            ch: 1,
            key: 60,
            vel: 100,
        },
    );
    assert_eq!(s.active_voices(), 0);
    let loud = block_rms(&mut s, 40);
    assert!(loud > 0.01, "{loud}");
    // The channel's volume applies.
    s.handle(
        0,
        &MidiMessage::ControlChange {
            ch: 1,
            cc: 7,
            value: 20,
        },
    );
    let soft = block_rms(&mut s, 40);
    assert!(soft < loud / 4.0, "{loud} → {soft}");
    // Back to the sampler: the organ's note ends, the sampler plays again.
    s.set_organ(1, None);
    block_rms(&mut s, 10);
    assert!(block_rms(&mut s, 10) < 1e-6);
    s.handle(
        0,
        &MidiMessage::NoteOn {
            ch: 1,
            key: 60,
            vel: 100,
        },
    );
    assert_eq!(s.active_voices(), 1);
}

#[test]
fn r59_the_organ_goes_through_the_parts_insert_and_ends_on_all_notes_off() {
    let mut s = Synth::new(&with_inserts(4));
    s.set_organ(0, Some(&fk_model::organ::OrganSettings::default()));
    s.set_insert(
        0,
        &fk_model::insert::InsertSettings {
            kind: fk_model::insert::InsertKind::Rotary,
            params: [0.5; 4],
            mix: 1.0,
        },
    );
    s.handle(
        0,
        &MidiMessage::NoteOn {
            ch: 0,
            key: 64,
            vel: 100,
        },
    );
    assert!(block_rms(&mut s, 40) > 0.005);
    s.handle(
        0,
        &MidiMessage::ControlChange {
            ch: 0,
            cc: 123,
            value: 0,
        },
    );
    block_rms(&mut s, 10);
    let mut buses = Buses::new(BLOCK);
    let mut n = 0.0;
    assert_no_alloc(|| {
        for _ in 0..200 {
            buses.clear(BLOCK);
            s.render(&mut buses, 0, BLOCK);
            n += buses.dry[0][..BLOCK].iter().map(|x| x.abs()).sum::<f32>();
        }
    });
    // Only the rotary's own tail is left, dying away.
    let mut last = Buses::new(BLOCK);
    s.render(&mut last, 0, BLOCK);
    assert!(n.is_finite());
    assert!(last.dry[0][..BLOCK].iter().all(|x| x.abs() < 0.01));
}
