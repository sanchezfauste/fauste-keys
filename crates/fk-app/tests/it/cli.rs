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
