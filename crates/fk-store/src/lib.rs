//! Persistence of Fauste Keys: paths, atomic writes, lenient configuration
//! loading (spec §5.3).

mod atomic;
mod config_io;
mod lenient;
mod paths;

pub use atomic::{backup_path, write_atomic};
pub use config_io::{LoadSource, LoadedConfig, load_config, save_config};
pub use paths::AppPaths;
