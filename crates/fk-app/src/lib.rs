//! Fauste Keys, the desktop application: the session that starts the
//! engine, the services thread, logging, crash reports, interface strings
//! and the egui interface (spec §6).

pub mod cli;
pub mod crash;
pub mod dialogs;
pub mod first_start;
pub mod i18n;
pub mod logging;
mod services;
pub mod session;
pub mod ui;

/// The application's identifier: the window's app id and the name of the
/// desktop entry in `packaging/linux`.
pub const APP_ID: &str = "com.sanchezfauste.FausteKeys";

/// What `main` runs once logging is up: the configuration's warnings go to
/// the log, the devices are made from the configuration, and the session
/// starts.
pub fn start_app(
    paths: fk_store::AppPaths,
    mut loaded: fk_store::LoadedConfig,
    make_devices: impl FnOnce(&fk_model::config::Config) -> session::Devices,
) -> session::Session {
    tracing::info!(source = ?loaded.source, "configuration loaded");
    for w in &loaded.warnings {
        tracing::warn!("{w}");
    }
    first_start::prefill_sources(&mut loaded, &first_start::system_dirs());
    let devices = make_devices(&loaded.config);
    session::Session::start_loaded(paths, loaded, devices)
}
