//! Where the app keeps its data (spec §5.3).

use std::io;
use std::path::PathBuf;

/// The app's directories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub data: PathBuf,
    pub logs: PathBuf,
}

impl AppPaths {
    /// `FAUSTE_KEYS_HOME` when set, else the platform data directory.
    pub fn resolve() -> io::Result<AppPaths> {
        Self::from_home(std::env::var_os("FAUSTE_KEYS_HOME").map(PathBuf::from))
    }

    /// The paths under `home`, or under the platform data directory when
    /// `home` is `None`.
    pub fn from_home(home: Option<PathBuf>) -> io::Result<AppPaths> {
        let data = match home {
            Some(home) => home,
            None => directories::ProjectDirs::from("", "", "fauste-keys")
                .map(|d| d.data_dir().to_path_buf())
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?,
        };
        Ok(AppPaths {
            logs: data.join("logs"),
            data,
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.data.join("config.json")
    }

    /// Where recordings go unless the configuration names a folder
    /// (Phase 6).
    pub fn recordings_dir(&self) -> PathBuf {
        self.data.join("Recordings")
    }

    /// The user's sound map (spec §4.3).
    pub fn sound_map_file(&self) -> PathBuf {
        self.data.join("soundmap.json")
    }

    /// The styles marked as favourites.
    pub fn favourites_file(&self) -> PathBuf {
        self.data.join("favourites.json")
    }

    /// The part mixer's volume overrides per style and song file.
    pub fn mixes_file(&self) -> PathBuf {
        self.data.join("mixes.json")
    }

    /// The panel as the player left it (R74).
    pub fn panel_file(&self) -> PathBuf {
        self.data.join("panel.json")
    }

    /// The setlists, one file each.
    pub fn setlists_dir(&self) -> PathBuf {
        self.data.join("setlists")
    }

    /// The registration banks, one file each.
    pub fn registrations_dir(&self) -> PathBuf {
        self.data.join("registrations")
    }

    /// The CLAP instruments the last plugin scan found: a cache.
    pub fn plugins_file(&self) -> PathBuf {
        self.data.join("plugins.json")
    }

    /// The style library's index: a cache, rebuilt when lost.
    pub fn library_file(&self) -> PathBuf {
        self.data.join("library.sqlite")
    }
}
