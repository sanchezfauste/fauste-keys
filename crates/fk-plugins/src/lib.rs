//! CLAP instrument hosting (Phase 4 spec §4.5).
//!
//! The only crate allowed `unsafe` (CLAUDE.md rule 6), and the only one
//! `fk-engine` reaches plugins through. A plugin runs in its own process
//! (`fauste-keys-plugin-host`); the app and that process share one mapped
//! file per plugin, the [`link`].

pub mod clap;
pub mod client;
pub mod link;
pub mod plugin;
#[cfg(feature = "testing")]
pub mod testing;
pub mod vst3;
mod wake;
