//! Audio: host, device, rate and buffer, and what the device does now.

use egui::Ui;
use fk_engine::audio::AudioStatus;
use fk_engine::conductor::Command;
use fk_engine::snapshot::AudioHost;

use super::{SettingsState, combo, row};
use crate::i18n::Arg;
use crate::session::ServiceRequest;
use crate::ui::app::Frame;
use crate::ui::status::latency;
use crate::ui::widgets::{self, edit_config};

const RATES: [u32; 3] = [44_100, 48_000, 96_000];
const BUFFERS: [u32; 5] = [64, 128, 256, 512, 1024];

/// The host and device being chosen, before Apply.
#[derive(Debug, Default)]
pub(crate) struct AudioDraft {
    /// Whether the device list was asked for since the tab opened.
    pub listed: bool,
    pub host: Option<Option<String>>,
    pub device: Option<Option<String>>,
}

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let titles = ["card-audio-output", "card-audio-now", "card-voice"];
    super::cards(ui, f, &titles, |ui, i| match i {
        0 => device(ui, f, &mut state.audio),
        1 => now(ui, f),
        _ => super::mic::show(ui, f, &mut state.mic),
    });
}

/// The output's choices, and applying them.
fn device(ui: &mut Ui, f: &Frame<'_>, d: &mut AudioDraft) {
    if !d.listed {
        d.listed = true;
        f.request(ServiceRequest::ListAudioDevices);
    }
    let cfg = &f.snap.config.audio;
    let default = f.t.tr("settings-default");
    let host = d.host.clone().unwrap_or_else(|| cfg.host.clone());
    let device = d.device.clone().unwrap_or_else(|| cfg.device.clone());
    let hosts: &[AudioHost] = &f.snap.audio_devices;

    let name = f.t.tr("settings-audio-host");
    row(ui, &name, |ui| {
        let mut chosen = host.clone();
        combo(
            ui,
            "audio-host",
            &name,
            host.clone().unwrap_or(default.clone()),
            |ui| {
                ui.selectable_value(&mut chosen, None, &default);
                for h in hosts {
                    ui.selectable_value(&mut chosen, Some(h.name.clone()), &h.name);
                }
            },
        );
        if chosen != host {
            d.host = Some(chosen);
            // Another host has other devices.
            d.device = Some(None);
        }
        let refresh = f.t.tr("settings-refresh");
        if widgets::action(ui, &refresh, &refresh, true, egui::Vec2::ZERO).clicked() {
            f.request(ServiceRequest::ListAudioDevices);
        }
    });
    let devices: Vec<String> = match &host {
        Some(h) => hosts.iter().find(|x| x.name == *h),
        None => hosts.first(),
    }
    .map(|h| h.devices.clone())
    .unwrap_or_default();
    let name = f.t.tr("settings-audio-device");
    row(ui, &name, |ui| {
        let mut chosen = device.clone();
        combo(
            ui,
            "audio-device",
            &name,
            device.clone().unwrap_or(default.clone()),
            |ui| {
                ui.selectable_value(&mut chosen, None, &default);
                for dev in &devices {
                    ui.selectable_value(&mut chosen, Some(dev.clone()), dev);
                }
            },
        );
        if chosen != device {
            d.device = Some(chosen);
        }
    });
    let next_start = f.t.tr("settings-next-start");
    let name = f.t.tr("settings-sample-rate");
    row(ui, &name, |ui| {
        let mut rate = cfg.sample_rate;
        combo(ui, "sample-rate", &name, format!("{rate} Hz"), |ui| {
            for r in RATES {
                ui.selectable_value(&mut rate, r, format!("{r} Hz"));
            }
        });
        if rate != cfg.sample_rate {
            edit_config(f, |c| c.audio.sample_rate = rate);
        }
        ui.weak(&next_start);
    });
    let name = f.t.tr("settings-buffer");
    let frames = |n: u32| f.t.tr_args("settings-frames", &[("n", Arg::from(n))]);
    row(ui, &name, |ui| {
        let mut buffer = cfg.buffer_frames;
        combo(ui, "buffer", &name, frames(buffer), |ui| {
            for b in BUFFERS {
                ui.selectable_value(&mut buffer, b, frames(b));
            }
        });
        if buffer != cfg.buffer_frames {
            edit_config(f, |c| c.audio.buffer_frames = buffer);
        }
        ui.weak(&next_start);
    });
    let changed = host != cfg.host || device != cfg.device;
    let apply = f.t.tr("settings-apply-audio");
    if widgets::action(ui, &apply, &apply, changed, egui::Vec2::ZERO).clicked() {
        edit_config(f, |c| {
            c.audio.host.clone_from(&host);
            c.audio.device.clone_from(&device);
        });
        f.send(Command::RestartAudio);
        d.host = None;
        d.device = None;
    }
}

/// What the device does now.
fn now(ui: &mut Ui, f: &Frame<'_>) {
    let report = f.snap.audio.as_ref();
    let status = match report.map(|a| &a.status) {
        Some(AudioStatus::Running { .. }) => f.t.tr("settings-audio-playing"),
        Some(AudioStatus::Lost { reason }) => {
            format!("{} ({reason})", f.t.tr("settings-audio-lost"))
        }
        None => f.t.tr("settings-unknown"),
    };
    row(ui, &f.t.tr("settings-audio-status"), |ui| {
        ui.label(status);
    });
    row(ui, &f.t.tr("settings-latency"), |ui| {
        ui.label(format!("{} ms", latency(report.map(|a| &a.status))));
    });
    let realtime = match report.and_then(|a| a.realtime) {
        Some(true) => f.t.tr("settings-realtime-granted"),
        Some(false) => f.t.tr("settings-realtime-refused"),
        None => f.t.tr("settings-unknown"),
    };
    row(ui, &f.t.tr("settings-realtime"), |ui| {
        ui.label(realtime);
    });
    row(ui, &f.t.tr("settings-xruns"), |ui| {
        ui.label(report.map_or(0, |a| a.xruns).to_string());
    });
}
