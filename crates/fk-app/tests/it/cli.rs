use std::ffi::OsString;

use fk_app::cli::{Invocation, parse, usage};

fn args(a: &[&str]) -> Vec<OsString> {
    a.iter().map(OsString::from).collect()
}

#[test]
fn version_and_help_flags() {
    assert_eq!(parse(args(&[])), Ok(Invocation::Run));
    assert_eq!(parse(args(&["--version"])), Ok(Invocation::Version));
    assert_eq!(parse(args(&["-V"])), Ok(Invocation::Version));
    assert_eq!(parse(args(&["--help"])), Ok(Invocation::Help));
    assert_eq!(parse(args(&["-h"])), Ok(Invocation::Help));
    assert!(usage().contains("--version"));
}

#[test]
fn unknown_flag_is_an_error() {
    let e = parse(args(&["--bogus"])).unwrap_err();
    assert!(e.contains("--bogus"), "{e}");
}

#[test]
fn the_window_has_the_application_icon() {
    let icon = fk_app::cli::window_icon().expect("the icon decodes");
    assert_eq!((icon.width, icon.height), (256, 256));
}

#[test]
fn the_app_id_names_the_desktop_entry() {
    let packaging = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/linux");
    let entry = std::fs::read_to_string(format!("{packaging}/{}.desktop", fk_app::APP_ID))
        .expect("a desktop entry named after the app id");
    assert!(entry.contains(&format!("StartupWMClass={}", fk_app::APP_ID)));
}
