#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::ControlAction;

use crate::fake::{FakeController, harness, harness_in};

type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;

/// Opens the settings on `tab`.
pub fn open(h: &mut H, tab: &str) {
    h.get_by_label("Settings").click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, tab)
        .click();
    h.run_steps(2);
}

/// The configurations sent, oldest first.
pub fn configs(fake: &FakeController) -> Vec<Config> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetConfig(c) => Some(*c),
            _ => None,
        })
        .collect()
}

/// Applies the last configuration sent, as the conductor would.
pub fn apply_last(fake: &FakeController) {
    if let Some(c) = configs(fake).pop() {
        fake.set(|s| s.config = Arc::new(c));
    }
}

#[test]
fn the_gear_opens_the_settings_and_back_returns() {
    let (mut h, _) = harness();
    h.get_by_label("Settings").click();
    h.run_steps(2);
    for tab in ["Audio", "MIDI", "Arranger", "Sound", "Interface"] {
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, tab)
                .is_some(),
            "{tab}"
        );
    }
    assert!(h.query_by_label("Back").is_some());
    assert!(h.query_by_label_contains("Main A").is_none());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Main A").is_some());
    h.get_by_label("Settings").click();
    h.run_steps(2);
    h.get_by_label("Back").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Main A").is_some());
}

#[test]
fn shortcuts_are_off_in_the_settings() {
    let (mut h, fake) = harness();
    h.get_by_label("Settings").click();
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert!(
        !fake
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::StartStop)))
    );
}

#[test]
fn language_switches_live() {
    let (mut h, fake) = harness_in("en-US");
    open(&mut h, "Interface");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Language")
        .click();
    h.run_steps(2);
    h.get_by_label("Español").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(last.ui.language.as_deref(), Some("es-ES"));
    apply_last(&fake);
    h.run_steps(3);
    assert!(
        h.query_by_role_and_label(egui::accesskit::Role::Button, "Interfaz")
            .is_some()
    );
    assert!(h.query_by_label("Interface").is_none());
}

#[test]
fn scale_sends_once_per_gesture() {
    let (mut h, fake) = harness();
    open(&mut h, "Interface");
    let slider = h.get_by_role_and_label(egui::accesskit::Role::Slider, "Interface scale");
    let rect = slider.rect();
    h.drag_at(rect.left_center() + egui::vec2(4.0, 0.0));
    h.run_steps(1);
    for dx in [20.0, 40.0, 60.0] {
        h.hover_at(rect.left_center() + egui::vec2(dx, 0.0));
        h.run_steps(1);
    }
    h.drop_at(rect.left_center() + egui::vec2(60.0, 0.0));
    h.run_steps(2);
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].ui.scale > 1.0);
}

#[test]
fn lyrics_size_slider_sends_config() {
    let (mut h, fake) = harness();
    open(&mut h, "Interface");
    let slider = h.get_by_role_and_label(egui::accesskit::Role::Slider, "Lyrics size on stage");
    let rect = slider.rect();
    h.drag_at(rect.left_center() + egui::vec2(4.0, 0.0));
    h.run_steps(1);
    h.hover_at(rect.right_center() - egui::vec2(4.0, 0.0));
    h.run_steps(1);
    h.drop_at(rect.right_center() - egui::vec2(4.0, 0.0));
    h.run_steps(2);
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].ui.lyrics_scale > 3.0);
}

fn combo_pick(h: &mut H, combo: &str, item: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, combo)
        .click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(2);
}

#[test]
fn audio_apply_restarts() {
    let (mut h, fake) = harness();
    fake.set(|s| s.audio_devices = crate::support::fake_hosts().into());
    open(&mut h, "Audio");
    combo_pick(&mut h, "Audio host", "ALSA");
    combo_pick(&mut h, "Audio device", "USB");
    h.get_by_label("Apply and restart audio").click();
    h.run_steps(2);
    let cmds = fake.commands();
    let n = cmds.len();
    assert!(n >= 2, "{cmds:?}");
    match &cmds[n - 2] {
        Command::SetConfig(c) => {
            assert_eq!(c.audio.host.as_deref(), Some("ALSA"));
            assert_eq!(c.audio.device.as_deref(), Some("USB"));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(cmds[n - 1], Command::RestartAudio));
}

#[test]
fn opening_audio_lists_the_devices() {
    use fk_app::session::ServiceRequest;
    let (mut h, fake) = harness();
    open(&mut h, "Audio");
    h.run_steps(5);
    let asked = fake
        .requests()
        .iter()
        .filter(|r| matches!(r, ServiceRequest::ListAudioDevices))
        .count();
    assert_eq!(asked, 1);
    h.get_by_label("Refresh").click();
    h.run_steps(2);
    let asked = fake
        .requests()
        .iter()
        .filter(|r| matches!(r, ServiceRequest::ListAudioDevices))
        .count();
    assert_eq!(asked, 2);
}

#[test]
fn audio_shows_priority_and_latency() {
    use fk_engine::audio::{AudioReport, AudioStatus};
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.audio = Some(AudioReport {
            status: AudioStatus::Running {
                rate: 48_000,
                block: 128,
            },
            realtime: Some(false),
            xruns: 0,
            contention: 0,
        })
    });
    open(&mut h, "Audio");
    assert!(h.query_by_label("2.7 ms").is_some());
    assert!(h.query_by_label("Refused").is_some());
}

#[test]
fn leaving_settings_cancels_learn() {
    let (mut h, fake) = harness();
    open(&mut h, "MIDI");
    fake.set(|s| s.learn = Some(ControlAction::Fill));
    h.run_steps(2);
    h.get_by_label("Back").click();
    h.run_steps(2);
    assert!(matches!(fake.commands().last(), Some(Command::Learn(None))));
}

#[test]
fn choosing_ports() {
    let (mut h, fake) = harness();
    fake.set(|s| s.ports = vec![("Piano".into(), true), ("Pads".into(), false)]);
    open(&mut h, "MIDI");
    h.get_by_label("All ports").click();
    h.run_steps(2);
    apply_last(&fake);
    h.run_steps(2);
    // Unticking "All ports" keeps every port open, now listed.
    assert_eq!(
        configs(&fake).pop().unwrap().midi.inputs,
        Some(vec!["Piano".to_owned(), "Pads".to_owned()])
    );
    h.get_by_label("Pads").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(last.midi.inputs, Some(vec!["Piano".to_owned()]));
}

#[test]
fn touch_curve_choice() {
    use fk_model::touch::VelocityCurve;
    let (mut h, fake) = harness();
    open(&mut h, "MIDI");
    assert!(h.query_by_label("Touch curve").is_some());
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Touch response")
        .click();
    h.run_steps(2);
    h.get_by_label("Hard").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(last.midi.touch, VelocityCurve::Hard);
}

fn source(name: &str, presets: &[(u16, u8, &str)], memory: u64) -> fk_engine::snapshot::SourceInfo {
    fk_engine::snapshot::SourceInfo {
        path: std::path::PathBuf::from(format!("/x/{name}")),
        name: name.into(),
        presets: presets
            .iter()
            .map(|(b, p, n)| (*b, *p, (*n).to_owned()))
            .collect(),
        memory,
        warnings: 0,
    }
}

#[test]
fn arranger_toggles_send_config() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    h.get_by_label("Bass inversion").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert!(last.arranger.bass_inversion);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Chord mode")
        .click();
    h.run_steps(2);
    h.get_by_label("Fingered").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(
        last.arranger.chord_mode,
        fk_model::config::ChordMode::Fingered
    );
}

#[test]
fn r74_remembering_the_panel_is_switched_in_arranger_settings() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    h.get_by_label("Remember the panel when the app closes")
        .scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Remember the panel when the app closes")
        .click();
    h.run_steps(2);
    assert!(!configs(&fake).pop().unwrap().panel.restore_at_start);
}

#[test]
fn split_point_sends_zones_on_release() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    let split = h.get_by_role_and_label(egui::accesskit::Role::SpinButton, "Split point");
    let c = split.rect().center();
    h.drag_at(c);
    h.run_steps(1);
    for dx in [10.0, 20.0, 30.0] {
        h.hover_at(c + egui::vec2(dx, 0.0));
        h.run_steps(1);
    }
    h.drop_at(c + egui::vec2(30.0, 0.0));
    h.run_steps(2);
    let zones: Vec<_> = fake
        .commands()
        .into_iter()
        .filter(|c| matches!(c, Command::SetZones(_)))
        .collect();
    assert_eq!(zones.len(), 1, "{zones:?}");
}

#[test]
fn sources_list_and_remove() {
    use fk_app::session::ServiceRequest;
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.sources = vec![
            source("gm.sf2", &[(0, 0, "Piano")], 30 << 20),
            source("pads.sfz", &[(0, 0, "Pad")], 12 << 20),
        ]
    });
    open(&mut h, "Sound");
    assert!(h.query_by_label_contains("30.0 MiB").is_some());
    h.get_by_label("Remove pads.sfz").click();
    h.run_steps(2);
    assert!(matches!(
        fake.commands().last(),
        Some(Command::RemoveSource(1))
    ));
    h.get_by_label("Add sound libraries…").click();
    h.run_steps(2);
    assert!(fake.requests().contains(&ServiceRequest::AddSources));
}

#[test]
fn a_substitution_is_fixed_from_the_picker() {
    use fk_engine::snapshot::Substitution;
    use fk_model::soundmap::{Fallback, Target};
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.sources = vec![source(
            "GM",
            &[(0, 0, "Piano"), (0, 33, "Fingered Bass")],
            1 << 20,
        )];
        s.substitutions = vec![Substitution {
            bank: 0,
            program: 33,
            level: Fallback::FirstSound,
        }];
    });
    open(&mut h, "Sound");
    h.get_by_label("Choose a sound for bank 0, program 34")
        .click();
    h.run_steps(2);
    h.get_by_label("034 Fingered Bass").click();
    h.run_steps(2);
    match fake.commands().last() {
        Some(Command::SetMapEntry(e)) => {
            assert_eq!((e.msb, e.lsb, e.program), (0, Some(0), Some(33)));
            assert_eq!(
                e.target,
                Some(Target::Bank {
                    source: "GM".into(),
                    bank: 0,
                    program: 33
                })
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn reverb_choice_is_live() {
    let (mut h, fake) = harness();
    open(&mut h, "Sound");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Reverb")
        .click();
    h.run_steps(2);
    h.get_by_label("Plate").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(last.sound.reverb_type, fk_model::config::ReverbType::Plate);
}

#[test]
fn leaving_with_the_gear_cancels_learn() {
    let (mut h, fake) = harness();
    open(&mut h, "MIDI");
    fake.set(|s| s.learn = Some(ControlAction::Fill));
    h.run_steps(2);
    h.get_by_label("Settings").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Main A").is_some());
    assert!(matches!(fake.commands().last(), Some(Command::Learn(None))));
}

/// Drags a spin button to the right over a few frames.
fn drag_spin(h: &mut H, name: &str) {
    let c = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, name)
        .rect()
        .center();
    h.drag_at(c);
    h.run_steps(1);
    for dx in [10.0, 20.0, 30.0, 40.0] {
        h.hover_at(c + egui::vec2(dx, 0.0));
        h.run_steps(1);
    }
    h.drop_at(c + egui::vec2(40.0, 0.0));
    h.run_steps(2);
}

#[test]
fn number_fields_send_once_per_gesture() {
    use fk_model::touch::VelocityCurve;
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    drag_spin(&mut h, "Taps for tap tempo");
    assert_eq!(configs(&fake).len(), 1);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.midi.touch = VelocityCurve::Fixed(64);
        s.config = Arc::new(c);
    });
    h.get_by_role_and_label(egui::accesskit::Role::Button, "MIDI")
        .click();
    h.run_steps(2);
    drag_spin(&mut h, "Fixed velocity");
    assert_eq!(configs(&fake).len(), 2);
}

#[test]
fn a_map_edit_keeps_the_adjustments_of_the_rule_in_effect() {
    use fk_engine::snapshot::Substitution;
    use fk_model::soundmap::{Fallback, MapEntry, SoundMap};
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.sources = vec![source(
            "GM",
            &[(0, 0, "Piano"), (8 * 128, 5, "Clavi")],
            1 << 20,
        )];
        s.substitutions = vec![Substitution {
            bank: 8 * 128,
            program: 5,
            level: Fallback::FirstSound,
        }];
        let mut map = SoundMap::default_map();
        map.entries = vec![MapEntry {
            msb: 8,
            lsb: None,
            program: Some(5),
            transpose: -12,
            ..MapEntry::default()
        }];
        s.sound_map = Arc::new(map);
    });
    open(&mut h, "Sound");
    h.get_by_label("Choose a sound for bank 1024, program 6")
        .click();
    h.run_steps(2);
    h.get_by_label("006 Clavi").click();
    h.run_steps(2);
    match fake.commands().last() {
        Some(Command::SetMapEntry(e)) => {
            assert_eq!((e.msb, e.lsb, e.program), (8, Some(0), Some(5)));
            assert_eq!(e.transpose, -12);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn escape_closes_a_popup_not_the_settings() {
    let (mut h, _fake) = harness();
    open(&mut h, "Sound");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Reverb")
        .click();
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(
        h.query_by_role_and_label(egui::accesskit::Role::ComboBox, "Reverb")
            .is_some()
    );
}

#[test]
fn library_page_removes_a_folder() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.library.folders = vec!["/a".to_owned(), "/b".to_owned()];
        s.config = Arc::new(c);
    });
    open(&mut h, "Library");
    h.get_by_label("Remove /a").click();
    h.run_steps(2);
    assert!(
        matches!(fake.commands().last(), Some(Command::RemoveLibraryFolder(p)) if p == &std::path::PathBuf::from("/a")),
        "{:?}",
        fake.commands()
    );
    h.get_by_label("Rescan").click();
    h.run_steps(2);
    let rescans = fake
        .library_requests
        .lock()
        .unwrap()
        .iter()
        .filter(|r| matches!(r, fk_library::LibraryRequest::Rescan { .. }))
        .count();
    assert_eq!(rescans, 1);
}

#[test]
fn slots_per_bank_is_set_in_the_arranger_page() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    drag_spin(&mut h, "Registration slots per bank");
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1);
    assert_ne!(sent[0].registration.slots_per_bank, 8);
}

#[test]
fn stage_mode_is_a_setting() {
    let (mut h, fake) = harness();
    open(&mut h, "Interface");
    h.get_by_label("Stage mode (full screen)").click();
    h.run_steps(2);
    let sent = configs(&fake);
    assert!(sent.last().is_some_and(|c| c.ui.stage_mode), "{sent:?}");
}

#[test]
fn sound_tab_links_the_sounds_guide() {
    let (mut h, _fake) = harness();
    open(&mut h, "Sound");
    assert!(h.query_by_label("Where to find sounds").is_some());
    let url = fk_app::ui::about::sounds_guide_url();
    assert!(url.starts_with(fk_app::ui::about::REPO_URL));
    assert!(
        url.ends_with(&format!(
            "/blob/v{}/docs/user/sounds.md",
            env!("CARGO_PKG_VERSION")
        )),
        "{url}"
    );
}

#[test]
fn plugin_folders_and_rescan() {
    use fk_app::session::ServiceRequest;
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.plugins.folders = vec!["/my/clap".into()];
        s.config = Arc::new(c);
    });
    open(&mut h, "Sound");
    assert!(h.query_by_label("/my/clap").is_some());
    assert!(
        h.query_by_label("No plugin instruments found yet.")
            .is_some()
    );
    h.get_by_label("Add plugin folder…").click();
    h.run_steps(2);
    assert!(fake.requests().contains(&ServiceRequest::AddPluginFolder));
    h.get_by_label("Remove plugin folder /my/clap").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::RemovePluginFolder(p) if p.as_os_str() == "/my/clap"))
    );
    h.get_by_label("Rescan plugins").click();
    h.run_steps(2);
    assert!(matches!(fake.commands().last(), Some(Command::ScanPlugins)));
    fake.set(|s| s.plugin_scan_running = true);
    h.run_steps(2);
    assert!(h.query_by_label("Looking for plugins…").is_some());
}

#[test]
fn full_keyboard_mode_is_offered() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Chord mode")
        .click();
    h.run_steps(2);
    h.get_by_label("Full keyboard").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(
        last.arranger.chord_mode,
        fk_model::config::ChordMode::FullKeyboard
    );
}

#[test]
fn harmony_type_is_chosen_in_arranger_settings() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Harmony type")
        .click();
    h.run_steps(2);
    h.get_by_label("Block").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(
        last.arranger.harmony.kind,
        fk_model::harmony::HarmonyType::Block
    );
}

#[test]
fn a_pad_file_is_chosen_off_the_ui_thread_and_cleared() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.pads.files[1] = Some("/pads/riff.mid".into());
        s.config = std::sync::Arc::new(c);
    });
    open(&mut h, "Arranger");
    h.get_by_label("Choose a file for pad 1").click();
    h.run_steps(2);
    assert!(
        fake.requests()
            .contains(&fk_app::session::ServiceRequest::PickPad(0))
    );
    h.get_by_label("Clear pad 2").click();
    h.run_steps(2);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        fk_engine::conductor::Command::SetPadFile { pad: 1, file: None }
    )));
}

#[test]
fn midi_output_port_routes_and_local_echo() {
    use fk_model::config::MidiOutRoute;
    let (mut h, fake) = harness();
    fake.set(|s| s.out_ports = vec!["Module".into()]);
    open(&mut h, "MIDI");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "MIDI output port")
        .click();
    h.run_steps(2);
    h.get_by_label("Module").click();
    h.run_steps(2);
    assert_eq!(
        configs(&fake).pop().unwrap().midi_out.port,
        Some("Module".to_owned())
    );
    apply_last(&fake);
    h.run_steps(2);
    h.get_by_role_and_label(
        egui::accesskit::Role::ComboBox,
        "Accompaniment to the output",
    )
    .click();
    h.run_steps(2);
    h.get_by_label("Output only").click();
    h.run_steps(2);
    assert_eq!(
        configs(&fake).pop().unwrap().midi_out.groups,
        [MidiOutRoute::Off, MidiOutRoute::OutOnly, MidiOutRoute::Off]
    );
    apply_last(&fake);
    h.run_steps(2);
    h.get_by_label("Local echo").click();
    h.run_steps(2);
    assert!(configs(&fake).pop().unwrap().midi.local_echo);
}

#[test]
fn microphone_device_and_voice_chain() {
    use fk_model::config::MicEcho;
    let (mut h, fake) = harness();
    fake.set(|s| s.audio_devices = crate::support::fake_hosts().into());
    open(&mut h, "Audio");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Microphone")
        .click();
    h.run_steps(2);
    h.get_by_label("Headset").click();
    h.run_steps(2);
    assert_eq!(
        configs(&fake).pop().unwrap().mic.device,
        Some("Headset".to_owned())
    );
    apply_last(&fake);
    h.run_steps(2);
    h.get_by_label("Voice echo").click();
    h.run_steps(2);
    assert_eq!(
        configs(&fake).pop().unwrap().mic.echo,
        Some(MicEcho::default())
    );
}

#[test]
fn r55_the_score_quantum_is_set_in_interface() {
    let (mut h, fake) = harness_in("en-US");
    open(&mut h, "Interface");
    combo_pick(&mut h, "Shortest note in a score", "Thirty-second notes");
    let last = configs(&fake).pop().unwrap();
    assert_eq!(last.score.quantum, fk_model::config::Quantum::ThirtySecond);
    assert!(
        h.query_by_role_and_label(egui::accesskit::Role::Slider, "Live staff bars")
            .is_some()
    );
}

#[test]
fn r83_the_late_chord_is_set_in_arranger_settings() {
    let (mut h, fake) = harness();
    open(&mut h, "Arranger");
    drag_spin(&mut h, "Late chord (ms)");
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1);
    assert_ne!(sent[0].arranger.late_chord_ms, 80);
}

#[test]
fn settings_use_the_desk_faders() {
    use egui::accesskit::Role;
    let (mut h, fake) = harness();
    open(&mut h, "Interface");
    for name in ["Interface scale", "Lyrics size on stage", "Live staff bars"] {
        let rect = h.get_by_role_and_label(Role::Slider, name).rect();
        assert_eq!(rect.height(), 28.0, "{name}");
    }
    // One step per arrow key.
    h.get_by_role_and_label(Role::Slider, "Lyrics size on stage")
        .focus();
    h.run_steps(1);
    let before = Config::default().ui.lyrics_scale;
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].ui.lyrics_scale, before + 0.25);
    // A press on the slot, held still, sends once, when let go.
    let rect = h
        .get_by_role_and_label(Role::Slider, "Live staff bars")
        .rect();
    h.drag_at(rect.right_center() - egui::vec2(2.0, 0.0));
    h.run_steps(3);
    assert_eq!(configs(&fake).len(), 1);
    h.drop_at(rect.right_center() - egui::vec2(2.0, 0.0));
    h.run_steps(2);
    let sent = configs(&fake);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[1].score.live_bars, 16);
}

/// The settings open on `tab` in a window of `size` points.
fn open_sized(lang: &str, size: egui::Vec2, settings: &str, tab: &str) -> H {
    let (mut h, _fake) = crate::fake::harness_sized(lang, size);
    h.get_by_label(settings).click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, tab)
        .click();
    h.run_steps(3);
    h
}

#[test]
fn a_wide_window_shows_the_settings_in_columns() {
    let h = open_sized("en-US", egui::vec2(1600.0, 870.0), "Settings", "Arranger");
    let left = |name: &str| h.get_by_label(name).rect().left();
    let chords = left("Chords");
    let harmony = left("Harmony settings");
    let pads = left("Phrase pads");
    assert!(chords + 420.0 < harmony && harmony + 420.0 < pads);
    // Nothing needs scrolling.
    for name in ["Stop plays the ending", "Clear pad 4", "Loop"] {
        for n in h.query_all_by_label(name) {
            assert!(n.rect().bottom() < 810.0, "{name}: {:?}", n.rect());
        }
    }
}

#[test]
fn a_narrow_window_shows_the_settings_in_one_column() {
    let h = open_sized("en-US", egui::vec2(800.0, 640.0), "Settings", "Arranger");
    let left = |name: &str| h.get_by_label(name).rect().left();
    assert_eq!(left("Chords"), left("Harmony settings"));
}

/// Long translations wrap inside their card.
#[test]
fn a_caption_never_meets_its_control() {
    for size in [
        egui::vec2(960.0, 640.0),
        egui::vec2(1280.0, 800.0),
        egui::vec2(1600.0, 870.0),
    ] {
        let h = open_sized("es-ES", size, "Ajustes", "Acompañamiento");
        let name = "Punto de relleno tardío (fracción del compás)";
        let caption = h
            .get_all_by_role_and_label(egui::accesskit::Role::Label, name)
            .next()
            .unwrap()
            .rect();
        let slider = h
            .get_by_role_and_label(egui::accesskit::Role::Slider, name)
            .rect();
        assert!(
            caption.right() < slider.left(),
            "{size}: {caption:?} {slider:?}"
        );
    }
}

#[test]
fn the_bindings_run_down_several_columns() {
    let h = open_sized("en-US", egui::vec2(1600.0, 870.0), "Settings", "Controls");
    let actions = fk_app::ui::format::bindable_actions();
    let t = fk_app::i18n::I18n::new(Some("en-US"));
    let reset = |a: &ControlAction| {
        let name = fk_app::ui::format::action_name(&t, *a);
        h.get_by_label(&format!("Reset {name}")).rect()
    };
    let first = reset(&actions[0]);
    let second = reset(&actions[1]);
    let last = reset(actions.last().unwrap());
    assert_eq!(first.left(), second.left());
    assert!(second.top() > first.top());
    assert!(last.left() > first.left() + 500.0);
    assert!(last.right() < 1600.0);
}
