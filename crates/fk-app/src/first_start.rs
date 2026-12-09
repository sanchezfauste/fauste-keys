//! The first start: on Linux, a General MIDI SoundFont installed with the
//! system is added to the sound sources, so the keyboard plays at once
//! (spec §4.3). No sound library is bundled.

use std::path::{Path, PathBuf};

use fk_store::{LoadSource, LoadedConfig};

/// Where Linux distributions install SoundFonts.
pub const SYSTEM_SOUNDFONT_DIRS: &[&str] = &["/usr/share/sounds/sf2", "/usr/share/soundfonts"];

/// The SoundFont to start with: a file whose name says General MIDI
/// (`gm`) in any of `dirs`, else the first one; by name within a
/// directory, directories in order.
pub fn find_system_soundfont(dirs: &[PathBuf]) -> Option<PathBuf> {
    let found: Vec<PathBuf> = dirs
        .iter()
        .flat_map(|dir| {
            let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| is_soundfont(p) && p.is_file())
                .collect();
            v.sort();
            v
        })
        .collect();
    let gm = found.iter().position(|p| names_gm(p)).unwrap_or(0);
    found.into_iter().nth(gm)
}

/// Adds a system SoundFont when this is a first start: no configuration
/// was saved before, and none was damaged or from a newer version.
pub fn prefill_sources(loaded: &mut LoadedConfig, dirs: &[PathBuf]) {
    let first = loaded.source == LoadSource::Defaults
        && loaded.quarantined.is_none()
        && loaded.warnings.is_empty()
        && loaded.config.sound.sources.is_empty();
    if !first {
        return;
    }
    if let Some(p) = find_system_soundfont(dirs) {
        tracing::info!("first start: using the system SoundFont {}", p.display());
        loaded
            .config
            .sound
            .sources
            .push(p.to_string_lossy().into_owned());
    }
}

/// The system directories on Linux; none elsewhere.
pub fn system_dirs() -> Vec<PathBuf> {
    if cfg!(target_os = "linux") {
        SYSTEM_SOUNDFONT_DIRS.iter().map(PathBuf::from).collect()
    } else {
        Vec::new()
    }
}

fn is_soundfont(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("sf2") || e.eq_ignore_ascii_case("sf3"))
}

fn names_gm(p: &Path) -> bool {
    p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
        s.to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == "gm" || w.starts_with("gm"))
    })
}
