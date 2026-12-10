use fk_model::setlist::{Setlist, SetlistEntry};
use fk_store::{load_setlists, save_setlist};

fn entry(bank: &str, slot: u8, note: &str) -> SetlistEntry {
    SetlistEntry {
        bank: bank.to_owned(),
        slot,
        note: note.to_owned(),
        ..SetlistEntry::default()
    }
}

#[test]
fn round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Setlist::new("Friday");
    s.entries = vec![entry("Gig", 0, "Opener"), entry("Gig", 3, "")];
    save_setlist(dir.path(), &s, 3).unwrap();
    save_setlist(dir.path(), &Setlist::new("Alpha"), 3).unwrap();
    save_setlist(dir.path(), &s, 3).unwrap();
    let (lists, warnings) = load_setlists(dir.path(), 3);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(lists, [Setlist::new("Alpha"), s]);
}

#[test]
fn a_bad_entry_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("x.json"),
        r#"{"schema_version":1,"name":"X","entries":[{"bank":"Gig","slot":1},{"slot":"two"}]}"#,
    )
    .unwrap();
    let (lists, warnings) = load_setlists(dir.path(), 3);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(lists[0].entries, [entry("Gig", 1, "")]);
}

#[test]
fn copies_keep_their_file() {
    let dir = tempfile::tempdir().unwrap();
    let body = r#"{"schema_version":1,"name":"Friday","entries":[]}"#;
    std::fs::write(dir.path().join("Friday.json"), body).unwrap();
    std::fs::write(dir.path().join("Friday copy.json"), body).unwrap();
    let (lists, warnings) = load_setlists(dir.path(), 0);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let got: Vec<(&str, &str)> = lists
        .iter()
        .map(|l| (l.name.as_str(), l.file.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("Friday", "Friday.json"),
            ("Friday (2)", "Friday copy.json")
        ]
    );
}

#[test]
fn missing_dir_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let (lists, warnings) = load_setlists(&dir.path().join("none"), 3);
    assert!(lists.is_empty() && warnings.is_empty());
}

#[test]
fn song_entries_round_trip_and_old_entries_have_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Setlist::new("Friday");
    s.entries = vec![
        entry("Gig", 0, ""),
        SetlistEntry {
            song: Some("/songs/Ballad.mid".to_owned()),
            ..SetlistEntry::default()
        },
    ];
    save_setlist(dir.path(), &s, 0).unwrap();
    let (lists, _) = load_setlists(dir.path(), 0);
    assert_eq!(lists[0].entries, s.entries);
    assert_eq!(lists[0].entries[0].song, None);
}
