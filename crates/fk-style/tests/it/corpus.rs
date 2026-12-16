//! Parses a local style collection on demand (`FK_TEST_STYLES`, default
//! `test-data/styles`). Never runs in CI. Fails only on a panic: damaged
//! files are expected in real collections and are reported, not failed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fk_style::{StyleWarning, TableKind, parse_mdb, parse_style};

const EXTENSIONS: [&str; 6] = ["sty", "prs", "bcs", "sst", "pst", "pcs"];

fn corpus_dir() -> PathBuf {
    std::env::var_os("FK_TEST_STYLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data/styles"))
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
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        {
            out.push(path);
        }
    }
}

/// The variant name of a warning, for counting.
fn kind(w: &StyleWarning) -> String {
    let text = format!("{w:?}");
    text.split(['(', ' ', '{'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[test]
#[ignore = "reads a local corpus; run with --ignored"]
fn corpus_parses_without_panic() {
    let dir = corpus_dir();
    let mut files = Vec::new();
    collect(&dir, &mut files);
    if files.is_empty() {
        println!("no style files under {}; nothing to check", dir.display());
        return;
    }
    let mut outcomes: BTreeMap<String, usize> = BTreeMap::new();
    let mut warnings: BTreeMap<String, usize> = BTreeMap::new();
    let mut lengths: BTreeMap<(String, usize), usize> = BTreeMap::new();
    let (mut decoded, mut clean) = (0usize, 0usize);
    let mut songs = 0usize;
    let (mut with_presets, mut presets) = (0usize, 0usize);
    let mut panics = Vec::new();
    let mut errors = Vec::new();
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        songs += std::panic::catch_unwind(|| parse_mdb(&bytes).len()).unwrap_or(0);
        let outcome = std::panic::catch_unwind(|| parse_style(&bytes, 8 << 20));
        let outcome = match outcome {
            Err(_) => {
                panics.push(path.display().to_string());
                "PANIC".to_owned()
            }
            Ok(Err(e)) => {
                errors.push(format!("{}: {e}", path.display()));
                format!("error: {e}")
            }
            Ok(Ok(style)) => {
                with_presets += usize::from(!style.presets.is_empty());
                presets += style.presets.len();
                for w in &style.warnings {
                    *warnings.entry(kind(w)).or_default() += 1;
                }
                for t in style.chord_tables.iter().flat_map(|g| &g.tables) {
                    let k = match t.kind {
                        TableKind::Ctab => "Ctab",
                        TableKind::Ctb2 => "Ctb2",
                    };
                    *lengths.entry((k.to_owned(), t.body.len())).or_default() += 1;
                    let mut w = Vec::new();
                    if t.decode(&mut w).is_some() {
                        decoded += 1;
                        if w.is_empty() {
                            clean += 1;
                        }
                    }
                }
                format!("ok {:?}", style.generation)
            }
        };
        *outcomes.entry(outcome).or_default() += 1;
    }
    println!("{} files under {}", files.len(), dir.display());
    for (outcome, n) in &outcomes {
        println!("{n:7}  {outcome}");
    }
    println!("warnings (count of occurrences):");
    for (w, n) in &warnings {
        println!("{n:9}  {w}");
    }
    println!("chord-table record lengths:");
    for ((k, len), n) in &lengths {
        println!("{n:9}  {k} {len}");
    }
    println!("chord tables decoded: {decoded}, without a fallback: {clean}");
    println!("song titles: {songs}");
    println!("styles with keyboard presets: {with_presets} ({presets} presets)");
    for e in errors.iter().take(15) {
        println!("ERROR {e}");
    }
    assert!(panics.is_empty(), "panics: {panics:?}");
}

/// R65: every style of the collection that parses is written and read
/// back as the same style (but warnings).
#[test]
#[ignore = "reads a local corpus; run with --ignored"]
fn corpus_round_trips_through_the_writer() {
    let dir = corpus_dir();
    let mut files = Vec::new();
    collect(&dir, &mut files);
    let (mut checked, mut differ) = (0usize, 0usize);
    for f in &files {
        let Ok(bytes) = std::fs::read(f) else {
            continue;
        };
        let Ok(mut first) = parse_style(&bytes, 1 << 24) else {
            continue;
        };
        first.warnings.clear();
        let written = fk_style::write_style(&first);
        let back = parse_style(&written, 1 << 24).map(|mut s| {
            s.warnings.clear();
            s
        });
        checked += 1;
        if back.as_ref() != Ok(&first) {
            differ += 1;
            if differ <= 5 {
                println!("differs: {}", f.display());
            }
        }
    }
    println!("{checked} styles written and read back, {differ} differ");
    assert_eq!(differ, 0);
}
