//! Fauste Keys, the desktop application: the session that starts the
//! engine, the services thread, logging, crash reports, interface strings
//! and the egui interface (spec §6).

pub mod cli;
pub mod crash;
pub mod dialogs;
pub mod i18n;
pub mod logging;
mod services;
pub mod session;
pub mod ui;

/// The application's identifier: window and data-folder names.
pub const APP_ID: &str = "fauste-keys";

/// What `main` runs once logging is up: the configuration's warnings go to
/// the log, the devices are made from the configuration, and the session
/// starts.
pub fn start_app(
    paths: fk_store::AppPaths,
    loaded: fk_store::LoadedConfig,
    make_devices: impl FnOnce(&fk_model::config::Config) -> session::Devices,
) -> session::Session {
    tracing::info!(source = ?loaded.source, "configuration loaded");
    for w in &loaded.warnings {
        tracing::warn!("{w}");
    }
    let devices = make_devices(&loaded.config);
    session::Session::start_loaded(paths, loaded.config, devices)
}
