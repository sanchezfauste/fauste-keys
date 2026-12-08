//! Loads local SFZ instruments (opt-in: `--ignored`; `FK_TEST_SFZ`,
//! default `test-data/sfz`).

use std::path::{Path, PathBuf};

use fk_model::config::SampleStorage;
use fk_synth::LoadOptions;
use fk_synth::sfz::{DiskFiles, load_sfz};

fn sfz_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            sfz_files(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sfz")) {
            out.push(p);
        }
    }
}

#[test]
#[ignore = "needs SFZ instruments on disk"]
fn sfz_corpus_loads_local_instruments() {
    let dir = std::env::var("FK_TEST_SFZ")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-data/sfz").into());
    let mut files = Vec::new();
    sfz_files(Path::new(&dir), &mut files);
    files.sort();
    if files.is_empty() {
        println!("no .sfz files under {dir}; nothing to check");
        return;
    }
    let opts = LoadOptions {
        storage: SampleStorage::I16,
        max_sample_bytes: 4 << 30,
        max_regions: 100_000,
        max_sfz_text_bytes: 16 << 20,
    };
    for path in files {
        let t = std::time::Instant::now();
        match load_sfz(&path, &DiskFiles, &opts) {
            Ok(bank) => {
                let i = &bank.presets[0].instrument;
                println!(
                    "{}: {} regions, {} samples, {} warnings, {:?}",
                    path.display(),
                    i.regions.len(),
                    i.samples.len(),
                    bank.warnings.len(),
                    t.elapsed()
                );
                for w in bank.warnings.iter().take(20) {
                    println!("  {w:?}");
                }
            }
            Err(e) => println!("{}: {e}", path.display()),
        }
    }
}
