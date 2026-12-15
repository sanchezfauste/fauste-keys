//! Test support: builds the test plugin and the helper binary once per
//! test process, in a target directory of their own (the outer
//! `cargo test` holds the main one's lock).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// What [`build_test_artifacts`] built.
#[derive(Clone, Debug)]
pub struct Artifacts {
    /// The Test Sine plugin library.
    pub plugin: PathBuf,
    /// `fauste-keys-plugin-host`.
    pub host: PathBuf,
}

/// Builds Test Sine and the helper (debug) and returns their paths.
#[allow(clippy::panic)]
pub fn build_test_artifacts() -> Artifacts {
    static BUILT: OnceLock<Artifacts> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let target = root.join("target").join("fk-plugins-test");
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
            let status = Command::new(cargo)
                .current_dir(&root)
                .env("CARGO_TARGET_DIR", &target)
                .args([
                    "build",
                    "-q",
                    "-p",
                    "fk-plugins-test-sine",
                    "-p",
                    "fk-plugins",
                    "--bins",
                    "--lib",
                ])
                .status();
            match status {
                Ok(s) if s.success() => {}
                other => panic!("building the test plugin failed: {other:?}"),
            }
            let dir = target.join("debug");
            Artifacts {
                plugin: dir.join(format!(
                    "{}fk_plugins_test_sine{}",
                    std::env::consts::DLL_PREFIX,
                    std::env::consts::DLL_SUFFIX
                )),
                host: dir.join(format!(
                    "fauste-keys-plugin-host{}",
                    std::env::consts::EXE_SUFFIX
                )),
            }
        })
        .clone()
}

/// Lays Test Sine out under `dir` as `sine.vst3`, the bundle this system
/// loads, and returns the bundle's path.
#[allow(clippy::panic)]
pub fn vst3_bundle(a: &Artifacts, dir: &Path) -> PathBuf {
    let bundle = dir.join("sine.vst3");
    let contents = bundle.join("Contents");
    let arch = std::env::consts::ARCH;
    let (folder, file) = if cfg!(target_os = "macos") {
        ("MacOS".to_owned(), "sine".to_owned())
    } else if cfg!(windows) {
        let a = if arch == "aarch64" { "arm64" } else { arch };
        (format!("{a}-win"), "sine.vst3".to_owned())
    } else {
        let a = if arch == "x86" { "i386" } else { arch };
        (format!("{a}-linux"), "sine.so".to_owned())
    };
    let lib_dir = contents.join(folder);
    let made = std::fs::create_dir_all(&lib_dir)
        .and_then(|()| std::fs::copy(&a.plugin, lib_dir.join(file)).map(|_| ()))
        .and_then(|()| {
            if cfg!(target_os = "macos") {
                std::fs::write(
                    contents.join("Info.plist"),
                    concat!(
                        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                        r#"<plist version="1.0"><dict>"#,
                        "<key>CFBundleExecutable</key><string>sine</string>",
                        "<key>CFBundleIdentifier</key><string>org.fauste-keys.test-sine</string>",
                        "<key>CFBundlePackageType</key><string>BNDL</string>",
                        "</dict></plist>"
                    ),
                )
            } else {
                Ok(())
            }
        });
    if let Err(e) = made {
        panic!("laying out the VST3 bundle failed: {e}");
    }
    bundle
}
