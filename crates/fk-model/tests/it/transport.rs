use assert_no_alloc::assert_no_alloc;
use fk_model::config::ArrangerConfig;
use fk_model::section::{Section, SectionSet, Variation};
use fk_model::transport::{Action, BarLine, Request, Transport};

use Section::{Ending, Intro, Main};
use Variation::{A, B, C, D};

fn full() -> SectionSet {
    let mut s = SectionSet::default();
    for i in 0..Section::COUNT {
        s.insert(Section::from_index(i).unwrap_or(Section::Main(A)));
    }
    s
}

fn only(list: &[Section]) -> SectionSet {
    let mut s = SectionSet::default();
    for x in list {
        s.insert(*x);
    }
    s
}

/// Fills off: this file's Task-2 tests switch variations without fills.
fn cfg() -> ArrangerConfig {
    ArrangerConfig {
        fill_on_change: false,
        ..ArrangerConfig::default()
    }
}

fn running_in(v: Variation) -> Transport {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Variation(v), 0.0, &c);
    assert_eq!(
        t.request(Request::StartStop, 0.0, &c),
        Action::Start(Main(v))
    );
    t
}

#[test]
fn r28_new_transport_is_stopped_with_main_a() {
    let t = Transport::new(full(), 13000, &cfg());
    assert!(!t.running());
    assert_eq!(t.current(), None);
    assert_eq!(t.selected_variation(), A);
    assert_eq!(t.tempo(), 13000);
    assert_eq!(t.armed_intro(), None);
    assert!(t.sync_start(), "sync start as configured (default on)");
    assert!(t.accompaniment());
}

#[test]
fn r14_start_plays_armed_intro_else_main() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    assert_eq!(t.request(Request::Intro(B), 0.0, &c), Action::None);
    assert_eq!(t.armed_intro(), Some(B));
    assert_eq!(
        t.request(Request::StartStop, 0.0, &c),
        Action::Start(Intro(B))
    );
    assert_eq!(t.current(), Some(Intro(B)));
    let mut fresh = Transport::new(full(), 12000, &c);
    assert_eq!(
        fresh.request(Request::StartStop, 0.0, &c),
        Action::Start(Main(A))
    );
    assert!(fresh.running());
}

#[test]
fn r14_intro_pressed_twice_while_stopped_disarms() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    t.request(Request::Intro(A), 0.0, &c);
    assert_eq!(t.armed_intro(), None);
}

#[test]
fn r14_start_stop_while_running_stops_now() {
    let c = cfg();
    let mut t = running_in(A);
    assert_eq!(t.request(Request::StartStop, 0.3, &c), Action::Stop);
    assert!(!t.running());
    assert_eq!(t.current(), None);
    assert_eq!(t.bar_line(false), BarLine::Continue, "nothing plays");
}

#[test]
fn r14_start_stop_with_stop_with_ending_plays_ending() {
    let c = ArrangerConfig {
        stop_with_ending: true,
        ..cfg()
    };
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::StartStop, 0.0, &c);
    assert_eq!(t.request(Request::StartStop, 0.5, &c), Action::None);
    assert_eq!(t.pending(), Some(Ending(A)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(A)));
}

#[test]
fn r14_start_stop_during_ending_stops_now() {
    let c = ArrangerConfig {
        stop_with_ending: true,
        ..cfg()
    };
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::StartStop, 0.0, &c);
    t.request(Request::Ending(B), 0.0, &c);
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(B)));
    assert_eq!(t.request(Request::StartStop, 0.2, &c), Action::Stop);
    assert!(!t.running());
}

#[test]
fn r15_sync_start_starts_on_first_chord() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    assert!(t.sync_start());
    assert_eq!(t.chord_zone_pressed(), Action::Start(Main(A)));

    let mut off = Transport::new(full(), 12000, &c);
    off.request(Request::Accompaniment(false), 0.0, &c);
    assert_eq!(off.chord_zone_pressed(), Action::None);
    assert_eq!(off.key_pressed(), Action::Start(Main(A)));

    let mut not_armed = Transport::new(full(), 12000, &c);
    not_armed.request(Request::SetSyncStart(false), 0.0, &c);
    assert_eq!(not_armed.chord_zone_pressed(), Action::None);
    assert_eq!(not_armed.key_pressed(), Action::None);
}

#[test]
fn r15_sync_start_uses_the_armed_intro() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Intro(C), 0.0, &c);
    assert_eq!(t.chord_zone_pressed(), Action::Start(Intro(C)));
    assert_eq!(t.chord_zone_pressed(), Action::None, "already running");
}

#[test]
fn r15b_sync_start_pressed_while_running_stops_and_waits_for_a_chord() {
    let c = cfg();
    let mut t = running_in(B);
    assert_eq!(t.request(Request::SyncStart, 0.4, &c), Action::Stop);
    assert!(!t.running());
    assert!(t.sync_start(), "armed, waiting for the next chord");
    assert_eq!(t.chord_zone_pressed(), Action::Start(Main(B)));
}

#[test]
fn r15b_sync_start_pressed_while_stopped_arms_and_disarms() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    assert!(t.sync_start());
    assert_eq!(t.request(Request::SyncStart, 0.0, &c), Action::None);
    assert!(!t.sync_start());
    assert_eq!(t.request(Request::SyncStart, 0.0, &c), Action::None);
    assert!(t.sync_start());
}

#[test]
fn r15b_a_recalled_sync_start_never_stops_the_style() {
    let c = cfg();
    let mut t = running_in(A);
    assert_eq!(
        t.request(Request::SetSyncStart(true), 0.4, &c),
        Action::None
    );
    assert!(t.running());
}

#[test]
fn r16_variation_change_without_fill_waits_for_bar() {
    let c = cfg();
    let mut t = running_in(A);
    assert_eq!(t.request(Request::Variation(C), 0.4, &c), Action::None);
    assert_eq!(t.pending(), Some(Main(C)));
    assert_eq!(t.current(), Some(Main(A)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));
    assert_eq!(t.current(), Some(Main(C)));
    assert_eq!(t.selected_variation(), C);

    let mut stopped = Transport::new(full(), 12000, &c);
    assert_eq!(
        stopped.request(Request::Variation(C), 0.0, &c),
        Action::None
    );
    assert_eq!(stopped.selected_variation(), C);
    assert_eq!(stopped.pending(), None);
}

#[test]
fn r16_next_variation_cycles() {
    let c = cfg();
    let mut t = running_in(D);
    t.request(Request::NextVariation, 0.0, &c);
    assert_eq!(t.pending(), Some(Main(A)));
}

#[test]
fn r17_ending_plays_next_bar_then_stops() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    let before = t.sync_start();
    t.chord_zone_pressed();
    assert_eq!(t.request(Request::Ending(B), 0.5, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(B)));
    assert_eq!(t.bar_line(false), BarLine::Continue);
    assert_eq!(t.bar_line(true), BarLine::Stop);
    assert!(!t.running());
    assert_eq!(t.sync_start(), before);
}

#[test]
fn r17_ending_during_ending_stops_next_bar() {
    let c = cfg();
    let mut t = running_in(A);
    t.request(Request::Ending(A), 0.0, &c);
    t.bar_line(false);
    assert_eq!(t.request(Request::Ending(A), 0.0, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Stop);
}

#[test]
fn r17_ending_during_intro_plays_ending_next_bar() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    t.request(Request::StartStop, 0.0, &c);
    t.request(Request::Ending(A), 0.3, &c);
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(A)));
}

#[test]
fn r18_sync_stop_releases_stop_and_chord_restarts() {
    let c = cfg();
    let mut t = running_in(B);
    t.request(Request::SetSyncStop(true), 0.0, &c);
    assert_eq!(t.chord_zone_released(), Action::Stop);
    assert!(!t.running());
    assert_eq!(t.chord_zone_pressed(), Action::Start(Main(B)));

    let mut off = running_in(B);
    off.request(Request::SetSyncStop(true), 0.0, &c);
    off.request(Request::Accompaniment(false), 0.0, &c);
    assert_eq!(off.chord_zone_released(), Action::None);
    assert!(off.running());
}

#[test]
fn r19_intro_returns_to_selected_variation() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    t.request(Request::Variation(C), 0.0, &c);
    t.request(Request::StartStop, 0.0, &c);
    assert_eq!(t.bar_line(false), BarLine::Continue);
    assert_eq!(t.bar_line(true), BarLine::Switch(Main(C)));

    let mut r = running_in(A);
    r.request(Request::Intro(B), 0.6, &c);
    assert_eq!(r.bar_line(false), BarLine::Switch(Intro(B)));
    assert_eq!(r.bar_line(true), BarLine::Switch(Main(A)));
}

#[test]
fn r19_variation_change_during_intro_only_selects() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    t.request(Request::StartStop, 0.0, &c);
    t.request(Request::Variation(D), 0.5, &c);
    assert_eq!(t.bar_line(false), BarLine::Continue);
    assert_eq!(t.bar_line(true), BarLine::Switch(Main(D)));
}

#[test]
fn r22_missing_sections_are_skipped() {
    let c = cfg();
    let mains = only(&[Main(A), Main(B)]);
    let mut t = Transport::new(mains, 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    assert_eq!(
        t.request(Request::StartStop, 0.0, &c),
        Action::Start(Main(A))
    );
    t.request(Request::Variation(D), 0.0, &c);
    assert_eq!(t.pending(), Some(Main(B)));
    t.request(Request::Ending(A), 0.0, &c);
    assert_eq!(t.bar_line(false), BarLine::Stop);
}

#[test]
fn r22_a_style_without_mains_cannot_start() {
    let c = cfg();
    let mut t = Transport::new(only(&[Intro(A)]), 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    assert_eq!(
        t.request(Request::StartStop, 0.0, &c),
        Action::Start(Intro(A))
    );
    assert_eq!(t.bar_line(true), BarLine::Stop, "nothing to continue with");

    let mut empty = Transport::new(SectionSet::default(), 12000, &c);
    assert_eq!(empty.request(Request::StartStop, 0.0, &c), Action::None);
    assert!(!empty.running());
}

#[test]
fn r23_main_loops_at_its_end() {
    let mut t = running_in(A);
    assert_eq!(t.bar_line(false), BarLine::Continue);
    assert_eq!(t.bar_line(true), BarLine::Switch(Main(A)));
}

#[test]
fn r13_load_while_stopped_resets() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Variation(C), 0.0, &c);
    t.load_style(full(), 9000, &c);
    assert_eq!(t.tempo(), 9000);
    assert_eq!(t.selected_variation(), A);
    let hold = ArrangerConfig {
        tempo_hold: true,
        ..cfg()
    };
    t.load_style(full(), 15000, &hold);
    assert_eq!(t.tempo(), 9000);
}

#[test]
fn r13_load_while_running_switches_same_kind_next_bar() {
    let c = cfg();
    let mut t = running_in(C);
    t.load_style(full(), 9000, &c);
    assert_eq!(t.pending(), Some(Main(C)), "same section in the new style");
    t.load_style(only(&[Main(A), Main(B)]), 9000, &c);
    assert_eq!(t.pending(), Some(Main(A)), "falls back to Main A");
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(A)));
    assert_eq!(t.tempo(), 12000, "tempo kept while running");
}

#[test]
fn transport_does_not_allocate() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    assert_no_alloc(|| {
        t.request(Request::StartStop, 0.0, &c);
        t.request(Request::Variation(B), 0.5, &c);
        t.bar_line(false);
        t.bar_line(true);
        t.chord_zone_pressed();
        t.request(Request::Ending(A), 0.1, &c);
        t.bar_line(false);
        t.request(Request::StartStop, 0.0, &c);
        t.load_style(full(), 10000, &c);
    });
}

// ---- Task 3: fills, break, tempo, transpose, mutes, panic ----

use fk_model::section::BREAK;
use fk_model::tap::TapTempo;
use fk_model::transport::{TEMPO_MAX, TEMPO_MIN};

fn fill(v: Variation) -> Section {
    Section::Fill { from: v, to: v }
}

/// Fills on change, late-fill threshold 0.75 (the default).
fn fills() -> ArrangerConfig {
    ArrangerConfig {
        fill_on_change: true,
        ..ArrangerConfig::default()
    }
}

fn running_with_fills(v: Variation, available: SectionSet) -> Transport {
    let c = fills();
    let mut t = Transport::new(available, 12000, &c);
    t.request(Request::Variation(v), 0.0, &c);
    t.request(Request::StartStop, 0.0, &c);
    t
}

#[test]
fn r16_variation_change_with_fill_plays_fill_then_target() {
    let c = fills();
    let mut t = running_with_fills(A, full());
    assert_eq!(t.request(Request::Variation(C), 0.9, &c), Action::None);
    assert_eq!(t.pending(), Some(fill(C)));
    assert_eq!(t.bar_line(false), BarLine::Switch(fill(C)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));
}

#[test]
fn r16_early_variation_change_enters_fill_now() {
    let c = fills();
    let mut t = running_with_fills(A, full());
    assert_eq!(
        t.request(Request::Variation(B), 0.5, &c),
        Action::Enter {
            section: fill(B),
            bar_fraction: 0.5
        }
    );
    assert_eq!(t.current(), Some(fill(B)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r20_early_fill_enters_now_at_same_position() {
    let c = fills();
    let mut t = running_with_fills(B, full());
    assert_eq!(
        t.request(Request::Fill, 0.25, &c),
        Action::Enter {
            section: fill(B),
            bar_fraction: 0.25
        }
    );
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r20_late_fill_waits_a_bar() {
    let c = fills();
    let mut t = running_with_fills(B, full());
    assert_eq!(t.request(Request::Fill, 0.8, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Switch(fill(B)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r20_missing_fill_uses_fallback_or_none() {
    let c = fills();
    let mains = only(&[Main(A), Main(B), Main(C), fill(A)]);
    let mut t = running_with_fills(B, mains);
    assert_eq!(
        t.request(Request::Fill, 0.1, &c),
        Action::Enter {
            section: fill(A),
            bar_fraction: 0.1
        }
    );
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)), "back to B");

    let no_fills = only(&[Main(A), Main(B), Main(C)]);
    let mut n = running_with_fills(A, no_fills);
    assert_eq!(n.request(Request::Fill, 0.1, &c), Action::None);
    assert_eq!(n.bar_line(false), BarLine::Continue);
    assert_eq!(n.request(Request::Variation(C), 0.1, &c), Action::None);
    assert_eq!(n.bar_line(false), BarLine::Switch(Main(C)));
}

#[test]
fn r20_fill_during_intro_or_ending_is_ignored() {
    let c = fills();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Intro(A), 0.0, &c);
    t.request(Request::StartStop, 0.0, &c);
    assert_eq!(t.request(Request::Fill, 0.1, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Continue);
}

#[test]
fn r16_second_variation_change_during_fill_retargets() {
    let c = fills();
    let mut t = running_with_fills(A, full());
    t.request(Request::Variation(C), 0.2, &c);
    assert_eq!(t.current(), Some(fill(C)));
    assert_eq!(t.request(Request::Variation(D), 0.6, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(D)));
}

#[test]
fn r21_break_returns_to_current_variation() {
    let c = fills();
    let mut t = running_with_fills(C, full());
    assert_eq!(
        t.request(Request::Break, 0.1, &c),
        Action::Enter {
            section: BREAK,
            bar_fraction: 0.1
        }
    );
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));

    let mut late = running_with_fills(C, full());
    assert_eq!(late.request(Request::Break, 0.9, &c), Action::None);
    assert_eq!(late.bar_line(false), BarLine::Switch(BREAK));
    assert_eq!(late.bar_line(false), BarLine::Switch(Main(C)));

    let mut none = running_with_fills(A, only(&[Main(A), fill(A)]));
    assert_eq!(none.request(Request::Break, 0.1, &c), Action::None);
    assert_eq!(none.bar_line(false), BarLine::Continue);
}

#[test]
fn r2b_accompaniment_toggle_is_state_only() {
    let c = fills();
    let mut t = running_with_fills(A, full());
    assert_eq!(
        t.request(Request::Accompaniment(false), 0.3, &c),
        Action::None
    );
    assert!(!t.accompaniment());
    assert!(t.running());
}

#[test]
fn r24_tempo_is_clamped() {
    let c = fills();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::SetTempo(10), 0.0, &c);
    assert_eq!(t.tempo(), TEMPO_MIN);
    t.request(Request::SetTempo(99_999), 0.0, &c);
    assert_eq!(t.tempo(), TEMPO_MAX);
    t.request(Request::SetTempo(9_850), 0.0, &c);
    assert_eq!(t.tempo(), 9_850);
}

#[test]
fn r24_tap_tempo_averages_last_taps() {
    let mut tap = TapTempo::new();
    assert_eq!(tap.tap(0, 4), None);
    assert_eq!(tap.tap(500_000, 4), None);
    assert_eq!(tap.tap(1_000_000, 4), None);
    assert_eq!(tap.tap(1_500_000, 4), Some(12_000));
    assert_eq!(
        tap.tap(2_100_000, 4),
        Some(11_250),
        "mean interval of the last 4 taps"
    );
    assert_eq!(tap.tap(6_200_000, 4), None, "a long gap starts over");
    assert_eq!(tap.tap(6_600_000, 2), Some(15_000));
}

#[test]
fn r25_transpose_is_clamped() {
    let c = fills();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Transpose(3), 0.0, &c);
    assert_eq!(t.transpose(), 3);
    t.request(Request::Transpose(20), 0.0, &c);
    assert_eq!(t.transpose(), 12);
    t.request(Request::Transpose(-30), 0.0, &c);
    assert_eq!(t.transpose(), -12);
}

#[test]
fn r26_mutes_toggle_per_part() {
    let c = fills();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::ToggleMute(3), 0.0, &c);
    assert_eq!(t.mutes(), 0b1000);
    t.request(Request::ToggleMute(3), 0.0, &c);
    assert_eq!(t.mutes(), 0);
    t.request(Request::ToggleMute(8), 0.0, &c);
    assert_eq!(t.mutes(), 0);
}

#[test]
fn r27_panic_stops_and_keeps_settings() {
    let c = fills();
    let mut t = running_with_fills(B, full());
    t.request(Request::Transpose(2), 0.0, &c);
    t.request(Request::ToggleMute(1), 0.0, &c);
    t.request(Request::SetTempo(9000), 0.0, &c);
    t.request(Request::Fill, 0.9, &c);
    assert_eq!(t.request(Request::Panic, 0.5, &c), Action::Stop);
    assert!(!t.running());
    assert_eq!(t.pending(), None);
    assert_eq!(
        (t.tempo(), t.transpose(), t.mutes(), t.selected_variation()),
        (9000, 2, 0b10, B)
    );
    assert_eq!(t.request(Request::Panic, 0.0, &c), Action::None);
}

#[test]
fn fills_and_tap_do_not_allocate() {
    let c = fills();
    let mut t = running_with_fills(A, full());
    let mut tap = TapTempo::new();
    assert_no_alloc(|| {
        t.request(Request::Fill, 0.2, &c);
        t.bar_line(false);
        t.request(Request::Variation(C), 0.9, &c);
        t.bar_line(false);
        t.request(Request::Break, 0.1, &c);
        t.bar_line(false);
        t.request(Request::Panic, 0.0, &c);
        for i in 0..6u64 {
            tap.tap(i * 400_000, 4);
        }
    });
}

// ---- Final review fixes ----

#[test]
fn r16_next_variation_skips_missing_mains() {
    let c = cfg();
    let mut t = Transport::new(only(&[Main(A), Main(B)]), 12000, &c);
    t.request(Request::StartStop, 0.0, &c);
    let mut played = Vec::new();
    for _ in 0..4 {
        t.request(Request::NextVariation, 0.5, &c);
        if let BarLine::Switch(s) = t.bar_line(false) {
            played.push(s);
        }
    }
    assert_eq!(played, vec![Main(B), Main(A), Main(B), Main(A)]);

    let f = fills();
    let mut t = Transport::new(only(&[Main(A), Main(B), fill(A), fill(B)]), 12000, &f);
    t.request(Request::StartStop, 0.0, &f);
    let mut mains = Vec::new();
    for _ in 0..4 {
        t.request(Request::NextVariation, 0.9, &f);
        t.bar_line(false);
        if let BarLine::Switch(s) = t.bar_line(false) {
            mains.push(s);
        }
    }
    assert_eq!(mains, vec![Main(B), Main(A), Main(B), Main(A)]);
}

#[test]
fn r17_start_stop_during_ending_restores_sync_start() {
    let c = ArrangerConfig {
        stop_with_ending: true,
        ..cfg()
    };
    let mut t = Transport::new(full(), 12000, &c);
    assert!(t.sync_start());
    t.chord_zone_pressed();
    t.request(Request::StartStop, 0.5, &c);
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(A)));
    assert_eq!(t.request(Request::StartStop, 0.2, &c), Action::Stop);
    assert!(t.sync_start(), "as before the start");
}

#[test]
fn r18_sync_stop_restart_keeps_sync_start_for_ending() {
    let c = ArrangerConfig {
        sync_stop: true,
        ..cfg()
    };
    let mut t = Transport::new(full(), 12000, &c);
    assert!(t.sync_start() && t.sync_stop());
    t.chord_zone_pressed();
    assert_eq!(t.chord_zone_released(), Action::Stop);
    assert_eq!(t.chord_zone_pressed(), Action::Start(Main(A)));
    t.request(Request::Ending(A), 0.0, &c);
    t.bar_line(false);
    assert_eq!(t.bar_line(true), BarLine::Stop);
    assert!(t.sync_start(), "the value from before the first start");
}

#[test]
fn r13_load_while_running_keeps_pending_requests() {
    let f = fills();
    // A fill toward C is playing: the new style continues to Main C.
    let mut t = running_with_fills(B, full());
    t.request(Request::Variation(C), 0.2, &f);
    assert_eq!(t.current(), Some(fill(C)));
    t.load_style(full(), 9000, &f);
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));

    // A pending variation change survives the load.
    let c = cfg();
    let mut t = running_in(A);
    t.request(Request::Variation(C), 0.5, &c);
    t.load_style(full(), 9000, &c);
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));

    // A pending ending survives, or stops when the new style lacks it.
    let mut t = running_in(A);
    t.request(Request::Ending(B), 0.5, &c);
    t.load_style(full(), 9000, &c);
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(B)));
    let mut t = running_in(A);
    t.request(Request::Ending(B), 0.5, &c);
    t.load_style(only(&[Main(A)]), 9000, &c);
    assert_eq!(t.bar_line(false), BarLine::Stop);
}

#[test]
fn r17_pending_ending_survives_variation_fill_and_break() {
    let f = ArrangerConfig {
        stop_with_ending: true,
        ..fills()
    };
    let mut t = Transport::new(full(), 12000, &f);
    t.request(Request::StartStop, 0.0, &f);
    t.request(Request::StartStop, 0.5, &f);
    assert_eq!(t.pending(), Some(Ending(A)));
    assert_eq!(t.request(Request::NextVariation, 0.9, &f), Action::None);
    assert_eq!(t.request(Request::Fill, 0.1, &f), Action::None);
    assert_eq!(t.request(Request::Break, 0.1, &f), Action::None);
    assert_eq!(t.pending(), Some(Ending(A)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(A)));
}

#[test]
fn r16_variation_after_late_fill_keeps_the_fill() {
    for c in [cfg(), fills()] {
        let mut t = Transport::new(full(), 12000, &c);
        t.request(Request::StartStop, 0.0, &c);
        t.request(Request::Fill, 0.9, &c);
        assert_eq!(t.pending(), Some(fill(A)));
        t.request(Request::Variation(B), 0.95, &c);
        assert_eq!(t.pending(), Some(fill(A)), "the requested fill stays");
        assert_eq!(t.bar_line(false), BarLine::Switch(fill(A)));
        assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
    }
}

#[test]
fn r17_ending_plays_as_is_after_load_or_intro_request() {
    let c = cfg();
    let mut t = running_in(A);
    t.request(Request::Ending(A), 0.0, &c);
    t.bar_line(false);
    t.load_style(full(), 9000, &c);
    t.request(Request::Intro(B), 0.0, &c);
    assert_eq!(t.pending(), None);
    assert_eq!(t.bar_line(false), BarLine::Continue);
    assert_eq!(t.bar_line(true), BarLine::Stop);
}

#[test]
fn r25_set_transpose_is_absolute_and_clamped() {
    let c = fills();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::Transpose(3), 0.0, &c);
    t.request(Request::SetTranspose(5), 0.0, &c);
    assert_eq!(t.transpose(), 5);
    t.request(Request::SetTranspose(-40), 0.0, &c);
    assert_eq!(t.transpose(), -12);
}

#[test]
fn r26_set_mutes_is_absolute() {
    let c = fills();
    let mut t = Transport::new(full(), 12000, &c);
    t.request(Request::ToggleMute(1), 0.0, &c);
    t.request(Request::SetMutes(0b1000), 0.0, &c);
    assert_eq!(t.mutes(), 0b1000);
    t.request(Request::SetMutes(0b1000), 0.0, &c);
    assert_eq!(t.mutes(), 0b1000);
}

#[test]
fn r34_stop_now_stops_without_ending() {
    let c = ArrangerConfig {
        stop_with_ending: true,
        ..cfg()
    };
    let mut t = running_in(B);
    assert_eq!(t.request(Request::StopNow, 0.5, &c), Action::Stop);
    assert!(!t.running());
    assert_eq!(t.selected_variation(), B);
}

#[test]
fn r34_stop_now_when_stopped_does_nothing() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    assert_eq!(t.request(Request::StopNow, 0.0, &c), Action::None);
    assert!(!t.running());
}

fn soloed(parts: &[u8]) -> Transport {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    for p in parts {
        t.request(Request::ToggleSolo(*p), 0.0, &c);
    }
    t
}

#[test]
fn r72_solo_silences_the_other_parts() {
    let t = soloed(&[2]);
    assert_eq!(t.solos(), 0b100);
    assert_eq!(t.silenced(), !0b100);
}

#[test]
fn r72_muted_soloed_part_stays_silent() {
    let c = cfg();
    let mut t = soloed(&[2, 3]);
    t.request(Request::ToggleMute(2), 0.0, &c);
    assert_eq!(t.silenced(), !0b1000);
}

#[test]
fn r72_last_solo_off_restores() {
    let c = cfg();
    let mut t = soloed(&[5]);
    t.request(Request::ToggleMute(1), 0.0, &c);
    t.request(Request::ToggleSolo(5), 0.0, &c);
    assert_eq!(t.solos(), 0);
    assert_eq!(t.silenced(), t.mutes());
    assert_eq!(t.silenced(), 0b10);
}

#[test]
fn r72_set_mutes_clears_solos() {
    let c = cfg();
    let mut t = soloed(&[0, 7]);
    t.request(Request::SetMutes(0b100), 0.0, &c);
    assert_eq!(t.solos(), 0);
    assert_eq!(t.silenced(), 0b100);
}

#[test]
fn r72_toggle_solo_out_of_range_ignored() {
    let t = soloed(&[8, 200]);
    assert_eq!(t.solos(), 0);
    assert_eq!(t.silenced(), 0);
}

/// Running `v` with fills off on change (the default).
fn running_plain(v: Variation, available: SectionSet) -> Transport {
    let c = ArrangerConfig::default();
    let mut t = Transport::new(available, 12000, &c);
    t.request(Request::Variation(v), 0.0, &c);
    t.request(Request::StartStop, 0.0, &c);
    t
}

#[test]
fn r16_variation_press_has_no_fill_by_default() {
    let c = ArrangerConfig::default();
    assert!(!c.fill_on_change, "auto fill is off by default");
    let mut t = running_plain(A, full());
    assert_eq!(t.request(Request::Variation(B), 0.1, &c), Action::None);
    assert_eq!(t.pending(), Some(Main(B)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r73_fill_to_plays_the_targets_fill_then_its_main() {
    let c = ArrangerConfig::default();
    let mut t = running_plain(A, full());
    assert_eq!(t.request(Request::FillTo(B), 0.9, &c), Action::None);
    assert_eq!(t.pending(), Some(fill(B)));
    assert_eq!(t.selected_variation(), B);
    assert_eq!(t.bar_line(false), BarLine::Switch(fill(B)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r73_early_fill_to_enters_the_fill_now() {
    let c = ArrangerConfig::default();
    let mut t = running_plain(A, full());
    assert_eq!(
        t.request(Request::FillTo(C), 0.25, &c),
        Action::Enter {
            section: fill(C),
            bar_fraction: 0.25
        }
    );
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));
}

#[test]
fn r73_fill_to_the_playing_variation_plays_its_fill() {
    let c = ArrangerConfig::default();
    let mut t = running_plain(B, full());
    assert_eq!(t.request(Request::FillTo(B), 0.9, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Switch(fill(B)));
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r73_fill_to_while_stopped_only_selects() {
    let c = ArrangerConfig::default();
    let mut t = Transport::new(full(), 12000, &c);
    assert_eq!(t.request(Request::FillTo(C), 0.0, &c), Action::None);
    assert_eq!(t.selected_variation(), C);
    assert_eq!(t.current(), None);
}

#[test]
fn r73_fill_to_retargets_a_playing_fill() {
    let c = ArrangerConfig::default();
    let mut t = running_plain(A, full());
    t.request(Request::FillTo(B), 0.2, &c);
    assert_eq!(t.current(), Some(fill(B)));
    assert_eq!(t.request(Request::FillTo(C), 0.5, &c), Action::None);
    assert_eq!(t.current(), Some(fill(B)), "no second fill");
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(C)));
}

#[test]
fn r73_fill_to_without_fills_switches_at_the_bar() {
    let c = ArrangerConfig::default();
    let mut t = running_plain(A, only(&[Main(A), Main(B)]));
    assert_eq!(t.request(Request::FillTo(B), 0.1, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Switch(Main(B)));
}

#[test]
fn r73_fill_to_keeps_a_pending_ending() {
    let c = ArrangerConfig::default();
    let mut t = running_plain(A, full());
    t.request(Request::Ending(A), 0.1, &c);
    assert_eq!(t.request(Request::FillTo(B), 0.1, &c), Action::None);
    assert_eq!(t.bar_line(false), BarLine::Switch(Ending(A)));
}

#[test]
fn r79_restart_only_acts_while_running_and_keeps_what_waits() {
    let c = cfg();
    let mut t = Transport::new(full(), 12000, &c);
    assert_eq!(t.request(Request::RestartSection, 0.0, &c), Action::None);
    let mut t = running_in(A);
    t.request(Request::Ending(A), 0.9, &c);
    assert_eq!(t.request(Request::RestartSection, 0.9, &c), Action::Restart);
    assert_eq!(t.pending(), Some(Ending(A)));
    assert_eq!(t.current(), Some(Main(A)));
}
