//! Command-line arguments: `--version` and `--help`, for packages and
//! smoke tests.

use std::ffi::OsString;

/// What the binary was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    Run,
    Version,
    Help,
}

/// Parses the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Invocation, String> {
    for arg in args {
        let text = arg.to_string_lossy();
        match text.as_ref() {
            "--version" | "-V" => return Ok(Invocation::Version),
            "--help" | "-h" => return Ok(Invocation::Help),
            // macOS passes a process serial number to apps it launches.
            a if a.starts_with("-psn_") => {}
            a => return Err(format!("unknown argument {a:?}; try --help")),
        }
    }
    Ok(Invocation::Run)
}

pub fn usage() -> String {
    format!(
        "fauste-keys {}\n\
         Turns a MIDI keyboard into an arranger keyboard.\n\n\
         Usage: fauste-keys [--version | --help]\n\n\
         Environment:\n  \
         FAUSTE_KEYS_HOME  the folder for settings and logs\n  \
         RUST_LOG          log filter (default: info)\n",
        env!("CARGO_PKG_VERSION")
    )
}

/// The application icon, for the window and the task bar.
pub fn window_icon() -> Option<egui::IconData> {
    const PNG: &[u8] = include_bytes!("../../../packaging/icons/fauste-keys-256.png");
    eframe::icon_data::from_png_bytes(PNG).ok()
}
