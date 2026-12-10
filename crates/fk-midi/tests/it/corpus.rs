//! Parses a local MIDI collection on demand (`FK_TEST_MIDI`, default
//! `test-data/midi`). Never runs in CI.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fk_midi::{Lyrics, Song, parse_smf};

fn corpus_dir() -> PathBuf {
    std::env::var_os("FK_TEST_MIDI")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data/midi"))
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["mid", "midi", "kar"].contains(&e.to_ascii_lowercase().as_str()))
        {
            out.push(path);
        }
    }
}

#[test]
#[ignore = "reads a local corpus; run with --ignored"]
fn corpus_parses_without_panic() {
    let dir = corpus_dir();
    let mut files = Vec::new();
    collect(&dir, &mut files);
    if files.is_empty() {
        println!("no MIDI files under {}; nothing to check", dir.display());
        return;
    }
    let mut outcomes: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut warned = Vec::new();
    let mut songs = Vec::new();
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let parsed = parse_smf(&bytes, 16 << 20);
        if let Ok(smf) = &parsed {
            let song = Song::from_smf(smf);
            let used: Vec<u8> = (1u8..)
                .zip(song.channels.iter())
                .filter(|(_, c)| c.has_notes)
                .map(|(n, _)| n)
                .collect();
            songs.push(format!(
                "{}: {} bars, {} events, {} tempos, channels {used:?}",
                path.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                song.bars(),
                song.events.len(),
                song.tempos.len()
            ));
            let lyrics = Lyrics::from_smf(smf);
            if !lyrics.is_empty() || !lyrics.credits.is_empty() || lyrics.title.is_some() {
                let first: Vec<String> = lyrics.lines.iter().take(2).map(|l| l.text()).collect();
                songs.push(format!(
                    "  lyrics: {} lines, {} credits, title {:?}, first {first:?}",
                    lyrics.lines.len(),
                    lyrics.credits.len(),
                    lyrics.title
                ));
            }
        }
        let outcome = match parsed {
            Ok(smf) if smf.warnings.is_empty() => "ok".to_owned(),
            Ok(smf) => {
                warned.push(format!("{}: {:?}", path.display(), smf.warnings));
                format!("ok-with-warnings ({:?})", smf.warnings.first())
            }
            Err(e) => {
                failures.push(format!("{}: {e}", path.display()));
                format!("error: {e}")
            }
        };
        *outcomes.entry(outcome).or_default() += 1;
    }
    println!("{} files under {}", files.len(), dir.display());
    for (outcome, n) in &outcomes {
        println!("{n:6}  {outcome}");
    }
    for s in &songs {
        println!("SONG {s}");
    }
    for w in warned.iter().take(20) {
        println!("WARNED {w}");
    }
    for f in failures.iter().take(20) {
        println!("FAILED {f}");
    }
    assert!(failures.is_empty(), "{} files failed", failures.len());
}
