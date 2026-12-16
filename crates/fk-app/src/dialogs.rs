//! The native file dialogs. They block until the user answers, so they run
//! on the services thread, never on the interface's (rule 8).

use std::path::PathBuf;

use crate::session::Dialogs;

/// Style file extensions (spec §1.1), any case.
pub const STYLE_EXTENSIONS: [&str; 12] = [
    "sty", "prs", "sst", "bcs", "pst", "pcs", "STY", "PRS", "SST", "BCS", "PST", "PCS",
];
/// MIDI song extensions, any case.
pub const SONG_EXTENSIONS: [&str; 6] = ["mid", "midi", "kar", "MID", "MIDI", "KAR"];
/// Sound library extensions.
pub const SOUND_EXTENSIONS: [&str; 6] = ["sf2", "sf3", "sfz", "SF2", "SF3", "SFZ"];

/// `path`, ending in `.sty` unless it has a style extension already.
pub fn with_style_extension(path: PathBuf) -> PathBuf {
    let has = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| STYLE_EXTENSIONS.contains(&e));
    if has {
        path
    } else {
        let mut s = path.into_os_string();
        s.push(".sty");
        PathBuf::from(s)
    }
}

/// `rfd`'s dialogs, with the filter names in the interface language.
pub struct RfdDialogs {
    pub style_filter: String,
    pub sound_filter: String,
    pub song_filter: String,
    /// The folder the last dialog ended in.
    last_dir: Option<PathBuf>,
}

impl RfdDialogs {
    pub fn new(style_filter: String, sound_filter: String, song_filter: String) -> RfdDialogs {
        RfdDialogs {
            style_filter,
            sound_filter,
            song_filter,
            last_dir: None,
        }
    }

    fn dialog(&self, name: &str, extensions: &[&str]) -> rfd::AsyncFileDialog {
        let mut d = rfd::AsyncFileDialog::new().add_filter(name, extensions);
        if let Some(dir) = &self.last_dir {
            d = d.set_directory(dir);
        }
        d
    }

    fn remember(&mut self, path: Option<&PathBuf>) {
        if let Some(dir) = path.and_then(|p| p.parent()) {
            self.last_dir = Some(dir.to_path_buf());
        }
    }
}

impl Dialogs for RfdDialogs {
    fn open_style(&mut self) -> Option<PathBuf> {
        let d = self.dialog(&self.style_filter, &STYLE_EXTENSIONS);
        let path = pollster::block_on(d.pick_file()).map(|f| f.path().to_path_buf());
        self.remember(path.as_ref());
        path
    }

    fn open_song(&mut self) -> Option<PathBuf> {
        let d = self.dialog(&self.song_filter, &SONG_EXTENSIONS);
        let path = pollster::block_on(d.pick_file()).map(|f| f.path().to_path_buf());
        self.remember(path.as_ref());
        path
    }

    fn add_sources(&mut self) -> Vec<PathBuf> {
        let d = self.dialog(&self.sound_filter, &SOUND_EXTENSIONS);
        let paths: Vec<PathBuf> = pollster::block_on(d.pick_files())
            .map(|files| files.iter().map(|f| f.path().to_path_buf()).collect())
            .unwrap_or_default();
        self.remember(paths.first());
        paths
    }

    fn save_style(&mut self, name: &str) -> Option<PathBuf> {
        let d = self
            .dialog(&self.style_filter, &["sty"])
            .set_file_name(format!("{name}.sty"));
        let path =
            pollster::block_on(d.save_file()).map(|f| with_style_extension(f.path().to_path_buf()));
        self.remember(path.as_ref());
        path
    }

    fn pick_folder(&mut self) -> Option<PathBuf> {
        let mut d = rfd::AsyncFileDialog::new();
        if let Some(dir) = &self.last_dir {
            d = d.set_directory(dir);
        }
        pollster::block_on(d.pick_folder()).map(|f| f.path().to_path_buf())
    }
}
