//! The panel kept for the next start (R74): what the player left on the
//! panel is captured, published once it rests for the services thread to
//! save, and returns at start, stopped.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fk_model::panel::{Panel, PanelPart};
use fk_model::section::Variation;
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use super::{Conductor, part_index};
use crate::command::RenderCommand;
use crate::snapshot::{DEFAULT_PART_VOLUME, Front};

#[derive(Default)]
pub(super) struct PanelKeeper {
    /// What is on disk, or on its way there.
    pub(super) shown: Arc<Panel>,
    /// Grows when `shown` is to be saved.
    pub(super) revision: u64,
    /// The style the player loaded last, or the restored one: kept while its
    /// file is gone (its drive is not connected).
    pub(super) style: Option<String>,
    /// The panel as last seen, and when it became so.
    seen: Option<(Panel, Instant)>,
    /// When the panel was restored, or last seen on its way to the render,
    /// and the blocks the render had played then; nothing is saved before.
    restored: Option<(Instant, u64)>,
    /// The restored panel has loaded and rested: what the conductor and
    /// the render report is the player's from now on.
    settled: bool,
}

impl Conductor {
    /// Puts back the panel left at the last start, everything stopped.
    pub(super) fn restore_panel(&mut self, panel: Option<Panel>, now: Instant) {
        self.panel.restored = Some((now, self.link.telemetry.blocks()));
        self.panel.settled = false;
        self.panel.seen = None;
        let Some(mut p) = panel else {
            return;
        };
        p.sanitize();
        self.panel.shown = Arc::new(p.clone());
        if !self.config.panel.restore_at_start {
            return;
        }
        if let Some(n) = self.banks.iter().position(|b| b.file == p.bank) {
            self.bank = n;
        }
        self.request(Request::Accompaniment(p.accompaniment));
        self.request(Request::SetMutes(p.mutes));
        self.request(Request::SetTranspose(p.transpose));
        // Now, for a style that is gone, and again once it has loaded,
        // which sets its own.
        let then = vec![Request::SetTempo(p.tempo), Request::Variation(p.variation)];
        for r in &then {
            self.request(*r);
        }
        self.panel.style = p.style.filter(|s| !s.is_empty());
        if let Some(path) = self.panel.style.as_ref().map(PathBuf::from) {
            self.on_load = Some((path.clone(), then));
            self.open_style(path);
        }
        if let Some(path) = p.song.map(PathBuf::from) {
            self.on_song_load =
                Some((path.clone(), p.song_tempo_ratio, p.song_mutes, p.song_solos));
            self.open_song(path);
        }
        if let Some(l) = p.chord_loop {
            self.load_loop(l);
        }
        let mut zones = self.zones;
        zones.accompaniment = p.left_chords;
        for (part, kept) in KeyboardPart::ALL.into_iter().zip(p.parts) {
            self.set_part_volume(part, kept.volume);
            self.set_octave(part, kept.octave);
            self.set_organ(part, kept.organ);
            self.set_arp(part, kept.arp);
            if kept.on {
                zones.enabled.insert(part);
            } else {
                zones.enabled.remove(part);
            }
        }
        if zones != self.zones {
            // Not `set_zones`: the split point, which the configuration keeps,
            // is the same.
            self.zones = zones;
            self.send(RenderCommand::SetZones(zones));
        }
        for (group, gain) in (0u8..).zip(p.group_volumes) {
            self.set_group_volume(group, gain);
        }
    }

    /// The panel as it is now.
    fn capture_panel(&self) -> Panel {
        let t = self.transport();
        let song = self.song.as_ref().filter(|_| self.front == Front::Song);
        let mut p = Panel {
            style: self.panel.style.clone(),
            tempo: self.link.telemetry.tempo(),
            variation: Variation::from_index(t.variation).unwrap_or(Variation::A),
            mutes: t.mutes,
            accompaniment: t.accompaniment,
            transpose: t.transpose,
            left_chords: self.zones.accompaniment,
            parts: KeyboardPart::ALL.map(|part| {
                let i = part_index(part);
                PanelPart {
                    volume: self
                        .part_volumes
                        .get(i)
                        .copied()
                        .unwrap_or(DEFAULT_PART_VOLUME),
                    octave: self.octaves.get(i).copied().unwrap_or(0),
                    on: self.zones.enabled.contains(part),
                    organ: self.organs.get(i).copied().flatten(),
                    arp: self.arps.get(i).copied().unwrap_or_default(),
                }
            }),
            group_volumes: self.group_volumes,
            bank: self
                .banks
                .get(self.bank)
                .map(|b| b.file.clone())
                .unwrap_or_default(),
            song: song.map(|s| s.path.to_string_lossy().into_owned()),
            song_tempo_ratio: song.map_or(100, |_| self.song_ratio),
            song_mutes: song.map_or(0, |_| self.song_mutes),
            song_solos: song.map_or(0, |_| self.song_solos),
            chord_loop: self.chord_loop.as_deref().cloned(),
        };
        p.sanitize();
        p
    }

    /// Whether what is on the panel is the player's: not a preview, not
    /// the style editor's style, nothing still loading.
    fn panel_is_the_players(&self) -> bool {
        let loading = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| self.loading.contains(p));
        self.editor.is_none()
            && !self.previewing()
            && !loading(&self.wanted_style)
            && !loading(&self.wanted_song)
    }

    /// Notes the panel, and publishes it once it has rested.
    pub(super) fn save_panel_when_rested(&mut self, now: Instant) {
        let Some((restored, blocks)) = self.panel.restored else {
            return;
        };
        if !self.config.panel.restore_at_start {
            self.panel.seen = None;
            return;
        }
        if !self.panel_is_the_players() {
            if !self.panel.settled {
                self.panel.restored = Some((now, self.link.telemetry.blocks()));
            }
            return;
        }
        let delay = Duration::from_millis(u64::from(self.config.tuning.mix_save_delay_ms));
        if !self.panel.settled {
            // The render reports what was restored a few blocks later, and
            // plays none until the audio device has opened.
            if self.link.telemetry.blocks() == blocks || !self.retry.is_empty() {
                self.panel.restored = Some((now, blocks));
                return;
            }
            self.panel.settled = now.saturating_duration_since(restored) >= delay;
            if !self.panel.settled {
                return;
            }
        }
        let panel = self.capture_panel();
        match &self.panel.seen {
            Some((seen, since)) if *seen == panel => {
                if now.saturating_duration_since(*since) >= delay {
                    self.publish_panel();
                }
            }
            _ => self.panel.seen = Some((panel, now)),
        }
    }

    /// Publishes the panel as last seen: the application is closing.
    pub(super) fn save_panel_now(&mut self, now: Instant) {
        self.save_panel_when_rested(now);
        self.publish_panel();
    }

    fn publish_panel(&mut self) {
        if let Some((seen, _)) = &self.panel.seen
            && *seen != *self.panel.shown
        {
            self.panel.shown = Arc::new(seen.clone());
            self.panel.revision += 1;
            self.changed = true;
        }
    }
}
