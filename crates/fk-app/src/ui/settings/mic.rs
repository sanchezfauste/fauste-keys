//! The microphone (Phase 6 design §6.3): its input device and channel, and
//! the voice chain. Shown on the Audio tab.

use egui::Ui;
use fk_model::config::{MicChannel, MicCompressor, MicConfig, MicEcho};

use super::{combo, row};
use crate::ui::app::Frame;
use crate::ui::widgets::{edit_config, gesture_number};

/// The numbers being dragged, before they are let go of.
#[derive(Debug, Default)]
pub(crate) struct MicDraft {
    gain: Option<f32>,
    low_cut: Option<u32>,
    threshold: Option<f32>,
    ratio: Option<f32>,
    makeup: Option<f32>,
    time: Option<u32>,
    feedback: Option<f32>,
    mix: Option<f32>,
    reverb: Option<u8>,
    chorus: Option<u8>,
}

/// A switch under the captions, lined up with the values.
fn switch(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(232.0);
        add(ui);
    });
}

fn edit_mic(f: &Frame<'_>, change: impl FnOnce(&mut MicConfig)) {
    edit_config(f, |c| change(&mut c.mic));
}

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, d: &mut MicDraft) {
    let t = f.t;
    let m = &f.snap.config.mic;
    let host = &f.snap.config.audio.host;
    let inputs: Vec<String> = match host {
        Some(h) => f.snap.audio_devices.iter().find(|x| x.name == *h),
        None => f.snap.audio_devices.first(),
    }
    .map(|h| h.inputs.clone())
    .unwrap_or_default();

    let name = t.tr("settings-mic");
    let none = t.tr("settings-mic-none");
    row(ui, &name, |ui| {
        let mut chosen = m.device.clone();
        combo(
            ui,
            "mic-device",
            &name,
            m.device.clone().unwrap_or_else(|| none.clone()),
            |ui| {
                ui.selectable_value(&mut chosen, None, &none);
                for i in &inputs {
                    ui.selectable_value(&mut chosen, Some(i.clone()), i);
                }
            },
        );
        if chosen != m.device {
            edit_mic(f, |c| c.device = chosen);
        }
    });
    if m.device.is_none() {
        return;
    }
    let name = t.tr("settings-mic-channel");
    row(ui, &name, |ui| {
        let first = t.tr("settings-mic-first");
        let mix = t.tr("settings-mic-mix");
        let mut chosen = m.channel;
        let shown = if m.channel == MicChannel::Mix {
            mix.clone()
        } else {
            first.clone()
        };
        combo(ui, "mic-channel", &name, shown, |ui| {
            ui.selectable_value(&mut chosen, MicChannel::First, &first);
            ui.selectable_value(&mut chosen, MicChannel::Mix, &mix);
        });
        if chosen != m.channel {
            edit_mic(f, |c| c.channel = chosen);
        }
    });
    let name = t.tr("settings-mic-gain");
    row(ui, &name, |ui| {
        if let Some(v) = gesture_number(ui, &mut d.gain, m.gain_db, -24.0..=24.0, &name) {
            edit_mic(f, |c| c.gain_db = v);
        }
    });
    let name = t.tr("settings-mic-low-cut");
    switch(ui, |ui| {
        let mut on = m.low_cut_hz.is_some();
        if ui.checkbox(&mut on, &name).changed() {
            edit_mic(f, |c| c.low_cut_hz = on.then_some(100));
        }
        if let Some(hz) = m.low_cut_hz {
            let hz_name = t.tr("settings-mic-low-cut-hz");
            if let Some(v) = gesture_number(ui, &mut d.low_cut, hz, 40..=300, &hz_name) {
                edit_mic(f, |c| c.low_cut_hz = Some(v));
            }
        }
    });
    let name = t.tr("settings-mic-compressor");
    switch(ui, |ui| {
        let mut on = m.compressor.is_some();
        if ui.checkbox(&mut on, &name).changed() {
            edit_mic(f, |c| c.compressor = on.then(MicCompressor::default));
        }
    });
    if let Some(comp) = m.compressor {
        let fields: [(&str, &mut Option<f32>, f32, std::ops::RangeInclusive<f32>); 3] = [
            (
                "settings-mic-threshold",
                &mut d.threshold,
                comp.threshold_db,
                -60.0..=0.0,
            ),
            ("settings-mic-ratio", &mut d.ratio, comp.ratio, 1.0..=20.0),
            (
                "settings-mic-makeup",
                &mut d.makeup,
                comp.makeup_db,
                0.0..=24.0,
            ),
        ];
        for (i, (key, held, value, range)) in fields.into_iter().enumerate() {
            let name = t.tr(key);
            row(ui, &name, |ui| {
                if let Some(v) = gesture_number(ui, held, value, range, &name) {
                    edit_mic(f, |c| {
                        if let Some(comp) = &mut c.compressor {
                            match i {
                                0 => comp.threshold_db = v,
                                1 => comp.ratio = v,
                                _ => comp.makeup_db = v,
                            }
                        }
                    });
                }
            });
        }
    }
    let name = t.tr("settings-mic-echo");
    switch(ui, |ui| {
        let mut on = m.echo.is_some();
        if ui.checkbox(&mut on, &name).changed() {
            edit_mic(f, |c| c.echo = on.then(MicEcho::default));
        }
    });
    if let Some(echo) = m.echo {
        let name = t.tr("settings-mic-echo-time");
        row(ui, &name, |ui| {
            if let Some(v) = gesture_number(ui, &mut d.time, echo.time_ms, 20..=2000, &name) {
                edit_mic(f, |c| {
                    if let Some(e) = &mut c.echo {
                        e.time_ms = v;
                    }
                });
            }
        });
        let fields: [(&str, &mut Option<f32>, f32); 2] = [
            ("settings-mic-echo-feedback", &mut d.feedback, echo.feedback),
            ("settings-mic-echo-mix", &mut d.mix, echo.mix),
        ];
        for (i, (key, held, value)) in fields.into_iter().enumerate() {
            let name = t.tr(key);
            let max = if i == 0 { 0.9 } else { 1.0 };
            row(ui, &name, |ui| {
                if let Some(v) = gesture_number(ui, held, value, 0.0..=max, &name) {
                    edit_mic(f, |c| {
                        if let Some(e) = &mut c.echo {
                            if i == 0 {
                                e.feedback = v;
                            } else {
                                e.mix = v;
                            }
                        }
                    });
                }
            });
        }
    }
    let name = t.tr("settings-mic-reverb");
    row(ui, &name, |ui| {
        if let Some(v) = gesture_number(ui, &mut d.reverb, m.reverb_send, 0..=127, &name) {
            edit_mic(f, |c| c.reverb_send = v);
        }
    });
    let name = t.tr("settings-mic-chorus");
    row(ui, &name, |ui| {
        if let Some(v) = gesture_number(ui, &mut d.chorus, m.chorus_send, 0..=127, &name) {
            edit_mic(f, |c| c.chorus_send = v);
        }
    });
}
