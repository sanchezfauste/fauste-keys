//! Fauste Keys, the desktop application: the session that starts the
//! engine, the services thread, logging, crash reports, interface strings
//! and the egui interface (spec §6).

pub mod cli;
pub mod crash;
pub mod i18n;
pub mod logging;
mod services;
pub mod session;
pub mod ui;

/// The application's identifier: window and data-folder names.
pub const APP_ID: &str = "fauste-keys";
