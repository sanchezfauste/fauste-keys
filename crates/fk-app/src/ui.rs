//! The egui interface (spec §6). It reads the conductor's snapshot and the
//! render's telemetry, and sends commands; it never blocks (rule 8).

pub mod about;
pub mod app;
mod cards;
pub mod computer_keys;
pub mod controller;
pub mod display;
mod editor;
pub mod fader;
pub mod fonts;
pub mod format;
mod grid;
pub mod key;
pub mod keyboard;
mod library;
mod lyrics;
pub(crate) mod parts;
pub mod picker;
pub mod pulse;
mod registrations;
mod rules;
mod score;
mod sections;
mod setlists;
mod settings;
pub mod shell;
pub mod shortcuts;
mod song;
mod stage;
mod status;
pub mod theme;
mod tone;
pub mod wheel;
mod widgets;
mod wings;
