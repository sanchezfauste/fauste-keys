//! The reference collection, opt-in: `FK_TEST_STYLES=<dir>`.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fk_library::{Index, Query};

#[test]
#[ignore = "needs a style collection in FK_TEST_STYLES"]
fn index_the_collection() {
    let Some(dir) = std::env::var_os("FK_TEST_STYLES") else {
        println!("FK_TEST_STYLES is not set; nothing to index");
        return;
    };
    let db = tempfile::tempdir().unwrap();
    let index = Index::open(&db.path().join("library.sqlite"));
    let roots = [std::path::PathBuf::from(dir)];
    for pass in ["first scan", "rescan"] {
        let t = Instant::now();
        let r = index.scan(
            &roots,
            fk_library::ScanLimits::same(8 << 20),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        println!("{pass}: {:?} {r:?}, {} styles", t.elapsed(), index.count());
    }
    for text in ["swing", "blue", "a", "rock ballad"] {
        let t = Instant::now();
        let n = index
            .search(&Query {
                text: text.to_owned(),
                folder: None,
                favourites: None,
                kind: None,
                limit: 500,
            })
            .len();
        println!("search {text:?}: {n} hits in {:?}", t.elapsed());
    }
}
