//! An instrument of either format, as the helper runs it: CLAP or VST3,
//! chosen by its path ([`crate::vst3::is_vst3`]). Both offer the same
//! surface; this forwards to the one loaded.

use std::path::Path;
use std::time::Duration;

use crate::clap::{self, PluginError, PluginInfo, WindowKind, WindowNews, WindowParent};
use crate::link::RawEvent;
use crate::vst3;

/// The instruments the plugin file or bundle at `path` offers.
pub fn scan_file(path: &Path) -> Result<Vec<PluginInfo>, PluginError> {
    if vst3::is_vst3(path) {
        vst3::scan_file(path)
    } else {
        clap::scan_file(path)
    }
}

pub enum Instrument {
    Clap(clap::Instance),
    Vst3(vst3::Instance),
}

pub enum Processor<'a> {
    Clap(clap::Processor<'a>),
    Vst3(vst3::Processor<'a>),
}

macro_rules! forward {
    ($self:ident, $i:ident => $e:expr) => {
        match $self {
            Instrument::Clap($i) => $e,
            Instrument::Vst3($i) => $e,
        }
    };
}

impl Instrument {
    /// Loads instrument `id` of the plugin at `path`; see the formats'
    /// own `Instance::load`.
    pub fn load(
        path: &Path,
        id: &str,
        rate: f64,
        max_block: u32,
    ) -> Result<Instrument, PluginError> {
        if vst3::is_vst3(path) {
            vst3::Instance::load(path, id, rate, max_block).map(Instrument::Vst3)
        } else {
            clap::Instance::load(path, id, rate, max_block).map(Instrument::Clap)
        }
    }

    pub fn name(&self) -> &str {
        forward!(self, i => i.name())
    }

    pub fn processor(&self) -> Option<Processor<'_>> {
        match self {
            Instrument::Clap(i) => i.processor().map(Processor::Clap),
            Instrument::Vst3(i) => i.processor().map(Processor::Vst3),
        }
    }

    pub fn tick(&self, wait: Duration) {
        forward!(self, i => i.tick(wait))
    }

    pub fn can_embed(&self) -> bool {
        forward!(self, i => i.can_embed())
    }

    pub fn create_window(&self, scale: f64) -> Result<WindowKind, PluginError> {
        forward!(self, i => i.create_window(scale))
    }

    pub fn attach_window(&self, parent: WindowParent) -> Result<(), PluginError> {
        forward!(self, i => i.attach_window(parent))
    }

    pub fn window_resized(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        forward!(self, i => i.window_resized(width, height))
    }

    pub fn close_window(&self) {
        forward!(self, i => i.close_window())
    }

    pub fn window_open(&self) -> bool {
        forward!(self, i => i.window_open())
    }

    pub fn take_window_news(&self) -> Vec<WindowNews> {
        forward!(self, i => i.take_window_news())
    }

    pub fn save_state(&self) -> Option<Vec<u8>> {
        forward!(self, i => i.save_state())
    }

    pub fn load_state(&self, bytes: &[u8]) -> bool {
        forward!(self, i => i.load_state(bytes))
    }
}

impl Processor<'_> {
    pub fn process(&mut self, frames: usize, events: &[RawEvent], l: &mut [f32], r: &mut [f32]) {
        match self {
            Processor::Clap(p) => p.process(frames, events, l, r),
            Processor::Vst3(p) => p.process(frames, events, l, r),
        }
    }
}
