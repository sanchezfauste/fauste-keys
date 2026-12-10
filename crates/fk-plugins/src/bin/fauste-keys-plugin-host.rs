//! `fauste-keys-plugin-host`: runs CLAP plugins outside the app, so a
//! plugin that crashes or stalls never takes the app or its audio down.
//! See `fk_plugins::client` for the protocol.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{TryRecvError, channel};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use fk_plugins::clap::{Instance, scan_file};
use fk_plugins::client::PluginEntry;
use fk_plugins::link::Link;

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scan") => {
            // A plugin hung while scanned ends with the app.
            std::thread::spawn(|| {
                let mut sink = Vec::new();
                let _ = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut sink);
                exit_soon();
            });
            for file in args.iter().skip(1) {
                scan(&PathBuf::from(file));
            }
            ExitCode::SUCCESS
        }
        Some("run") => match run(args.get(1..).unwrap_or_default()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                say(&format!("error {e}"));
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!(
                "usage: fauste-keys-plugin-host scan FILE... | run --link F --plugin F --id ID --rate HZ --block N"
            );
            ExitCode::FAILURE
        }
    }
}

/// The app is gone (stdin closed): the main loop gets a moment to end
/// cleanly, then the process ends even if the plugin hangs.
fn exit_soon() {
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::process::exit(0);
}

fn scan(file: &std::path::Path) {
    let Ok(found) = scan_file(file) else {
        return;
    };
    for p in found.into_iter().filter(|p| p.instrument) {
        let entry = PluginEntry {
            id: p.id,
            name: p.name,
            vendor: p.vendor,
            path: file.to_string_lossy().into_owned(),
        };
        if let Ok(line) = serde_json::to_string(&entry) {
            say(&line);
        }
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Result<&'a str, String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
        .ok_or_else(|| format!("missing {name}"))
}

enum Line {
    State,
    Load(String),
    Quit,
}

fn run(args: &[String]) -> Result<(), String> {
    let link_path = PathBuf::from(flag(args, "--link")?);
    let plugin = PathBuf::from(flag(args, "--plugin")?);
    let id = flag(args, "--id")?;
    let rate: f64 = flag(args, "--rate")?.parse().map_err(|_| "bad --rate")?;
    let block: u32 = flag(args, "--block")?.parse().map_err(|_| "bad --block")?;
    let link = Link::open(&link_path).map_err(|e| format!("link: {e}"))?;
    let block = block.min(link.max_block() as u32).max(1);
    let inst = Instance::load(&plugin, id, rate, block).map_err(|e| format!("{id}: {e}"))?;
    say("ready");

    // stdin on a thread of its own, read by the main loop.
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let msg = match line.split_once(' ') {
                _ if line == "state" => Line::State,
                _ if line == "quit" => Line::Quit,
                Some(("load", b64)) => Line::Load(b64.to_owned()),
                _ => continue,
            };
            if tx.send(msg).is_err() {
                return;
            }
        }
        let _ = tx.send(Line::Quit);
        exit_soon();
    });

    // The audio thread serves the link; the main thread makes the
    // plugin's main-thread calls (CLAP's thread rules).
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let audio = scope.spawn(|| serve(&inst, &link, &stop));
        loop {
            match rx.try_recv() {
                Ok(Line::State) => match inst.save_state() {
                    Some(bytes) => say(&format!("state {}", B64.encode(bytes))),
                    None => say("state -"),
                },
                Ok(Line::Load(b64)) => {
                    let ok = B64.decode(b64).is_ok_and(|bytes| inst.load_state(&bytes));
                    say(if ok { "ok" } else { "error load" });
                }
                Ok(Line::Quit) | Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {
                    if audio.is_finished() {
                        break;
                    }
                    inst.tick(Duration::from_millis(5));
                }
            }
        }
        stop.store(true, Ordering::Release);
    });
    Ok(())
}

/// The audio thread: each request of the link, until it is stopped or
/// `stop` is set.
fn serve(inst: &Instance, link: &Link, stop: &AtomicBool) {
    let mut p = inst.processor();
    let frames = link.max_block();
    let (mut l, mut r) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let mut events = Vec::with_capacity(1024);
    loop {
        if let Some((seq, n)) = link.next_request(stop) {
            let n = (n as usize).min(frames);
            link.events(&mut events);
            p.process(n, &events, &mut l, &mut r);
            link.write_audio(l.get(..n).unwrap_or(&[]), r.get(..n).unwrap_or(&[]));
            link.complete(seq);
            continue;
        }
        if link.stopped() || stop.load(Ordering::Acquire) {
            return;
        }
    }
}
