//! Fauste Keys.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;
use std::sync::Arc;

use fk_app::cli::{self, Invocation};
use fk_app::crash::{Reports, install_panic_hook};
use fk_app::dialogs::RfdDialogs;
use fk_app::i18n::I18n;
use fk_app::session::Devices;
use fk_app::ui::app::AppUi;
use fk_app::ui::shell::Shell;
use fk_app::{APP_ID, logging, start_app};
use fk_control::{MidirOutput, MidirSystem};
use fk_engine::audio::{ClockMode, CpalDevice};
use fk_model::config::Limits;
use fk_store::{AppPaths, load_config};

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Invocation::Version) => {
            println!("fauste-keys {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Invocation::Help) => {
            print!("{}", cli::usage());
            ExitCode::SUCCESS
        }
        Ok(Invocation::Run) => match run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("fauste-keys: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("fauste-keys: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let paths = AppPaths::resolve().map_err(|e| format!("no folder for the app's data: {e}"))?;
    // The configuration first: it sets the log's limits. Its warnings are
    // logged once logging is up.
    let loaded = load_config(
        &paths.config_file(),
        Limits::default().backup_count as usize,
    );
    let limits = loaded.config.limits.clone();
    let _log = logging::init(&paths.logs, limits.log_file_mb, limits.log_files);
    install_panic_hook(Arc::new(Reports::new(
        paths.logs.clone(),
        limits.max_crash_reports as usize,
    )));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");
    let i18n = I18n::new(loaded.config.ui.language.as_deref());
    let dialogs = RfdDialogs::new(
        i18n.tr("dialog-style-filter"),
        i18n.tr("dialog-sound-filter"),
        i18n.tr("dialog-song-filter"),
    );
    let data = paths.data.clone();
    let session = start_app(paths, loaded, |cfg| Devices {
        audio: Box::new(CpalDevice::new(cfg.audio.clone())),
        midi: Box::new(MidirSystem),
        midi_out: Box::new(MidirOutput),
        mic: Box::new(fk_engine::mic::CpalMic),
        dialogs: Box::new(dialogs),
        audio_list: Box::new(CpalAudioList),
        clock: ClockMode::Thread,
    });
    let controller = Arc::new(session.controller());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(i18n.tr("app-name"))
        // Matches the desktop entry, so the window gets its icon and name.
        .with_app_id(APP_ID)
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size(fk_app::ui::app::MIN_WINDOW);
    if let Some(icon) = cli::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        // The window's size and position come back at the next start.
        persist_window: true,
        persistence_path: Some(data.join("window.ron")),
        ..Default::default()
    };
    let result = eframe::run_native(
        APP_ID,
        options,
        Box::new(move |_cc| Ok(Box::new(Shell::new(AppUi::new(controller, i18n))))),
    );
    // The window is closed: save and stop.
    session.shutdown();
    tracing::info!("stopped");
    result.map_err(|e| e.to_string())
}

/// The cpal hosts and their output and input devices.
struct CpalAudioList;

impl fk_app::session::AudioList for CpalAudioList {
    fn list(&self) -> Vec<fk_engine::snapshot::AudioHost> {
        fk_backends::CpalBackend::hosts()
            .into_iter()
            .map(|name| {
                let devices =
                    fk_backends::CpalBackend::output_devices(Some(&name)).unwrap_or_else(|e| {
                        tracing::warn!("cannot list the devices of {name}: {e}");
                        Vec::new()
                    });
                let inputs =
                    fk_backends::CpalBackend::input_devices(Some(&name)).unwrap_or_default();
                fk_engine::snapshot::AudioHost {
                    name,
                    devices,
                    inputs,
                }
            })
            .collect()
    }
}
