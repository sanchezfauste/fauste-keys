//! Fauste Keys.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

use fk_app::cli::{self, Invocation};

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
        Ok(Invocation::Run) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fauste-keys: {e}");
            ExitCode::FAILURE
        }
    }
}
