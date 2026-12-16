use fk_model::registration::{Bank, Registration};
use fk_store::{bank_file_name, load_banks, save_bank};

fn named(n: &str, tempo: u32) -> Registration {
    Registration {
        name: n.to_owned(),
        tempo,
        ..Registration::default()
    }
}

#[test]
fn save_and_load_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bank::new("Zeta");
    b.slots = vec![
        Some(named("Ballad", 8_000)),
        None,
        Some(named("Rock", 13_000)),
    ];
    save_bank(dir.path(), &b, 3).unwrap();
    save_bank(dir.path(), &Bank::new("Alpha"), 3).unwrap();
    // A second save keeps one file per bank (backups are not banks).
    save_bank(dir.path(), &b, 3).unwrap();
    let (banks, warnings) = load_banks(dir.path(), 3);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(banks, [Bank::new("Alpha"), b]);
}

#[test]
fn a_damaged_slot_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("gig.json"),
        r#"{"schema_version":1,"name":"Gig","slots":[{"name":"A","tempo":9000},{"tempo":"fast"}]}"#,
    )
    .unwrap();
    let (banks, warnings) = load_banks(dir.path(), 3);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].name, "Gig");
    assert_eq!(banks[0].slots, [Some(named("A", 9_000)), None]);
}

#[test]
fn values_out_of_range_are_brought_in() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("x.json"),
        r#"{"name":"X","slots":[{"tempo":1,"transpose":99}]}"#,
    )
    .unwrap();
    let (banks, _) = load_banks(dir.path(), 3);
    let r = banks[0].slots[0].clone().unwrap();
    assert_eq!((r.tempo, r.transpose), (500, 12));
}

#[test]
fn a_damaged_file_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.json");
    std::fs::write(&path, "{ not json").unwrap();
    let (banks, warnings) = load_banks(dir.path(), 3);
    assert!(banks.is_empty());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!path.exists());
}

#[test]
fn file_names_are_safe() {
    assert_eq!(bank_file_name("Gig: 12/24"), "Gig_ 12_24.json");
    assert_eq!(bank_file_name("  "), "bank.json");
    assert_eq!(bank_file_name("Bank 1"), "Bank 1.json");
}

#[test]
fn missing_dir_is_no_banks() {
    let dir = tempfile::tempdir().unwrap();
    let (banks, warnings) = load_banks(&dir.path().join("none"), 3);
    assert!(banks.is_empty() && warnings.is_empty());
}

#[test]
fn banks_keep_their_file_and_unique_names() {
    let dir = tempfile::tempdir().unwrap();
    let one = r#"{"schema_version":1,"name":"Gig","slots":[{"name":"one"}]}"#;
    let two = r#"{"schema_version":1,"name":"Gig","slots":[{"name":"two"}]}"#;
    std::fs::write(dir.path().join("Gig.json"), one).unwrap();
    std::fs::write(dir.path().join("Gig copy.json"), two).unwrap();
    let (banks, warnings) = load_banks(dir.path(), 0);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let mut seen: Vec<(String, String)> = banks
        .iter()
        .map(|b| (b.name.clone(), b.file.clone()))
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("Gig".to_owned(), "Gig.json".to_owned()),
            ("Gig (2)".to_owned(), "Gig copy.json".to_owned())
        ]
    );
    for b in &banks {
        save_bank(dir.path(), b, 0).unwrap();
    }
    let again = load_banks(dir.path(), 0).0;
    let first = |n: &str| {
        again.iter().find(|b| b.name == n).unwrap().slots[0]
            .clone()
            .unwrap()
            .name
    };
    assert_eq!(first("Gig"), "one");
    assert_eq!(first("Gig (2)"), "two");
}

#[test]
fn a_bad_part_volume_keeps_the_registration() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("x.json"),
        r#"{"name":"X","slots":[
            {"name":"A","style_volumes":[300,"loud",50,null,-4]},
            {"name":"B","song_volumes":"all"},
            {"name":"C","style_volumes":[1,2,3,4,5,6,7,8,9,10]}
        ]}"#,
    )
    .unwrap();
    let (banks, _) = load_banks(dir.path(), 3);
    let slot = |i: usize| banks[0].slots[i].clone().expect("the slot stays");
    let a = slot(0);
    assert_eq!(a.name, "A");
    assert_eq!(
        a.style_volumes,
        Some([Some(127), None, Some(50), None, None, None, None, None])
    );
    assert_eq!(slot(1).song_volumes, None, "a damaged list is no mix");
    assert_eq!(
        slot(2).style_volumes,
        Some([1, 2, 3, 4, 5, 6, 7, 8].map(Some)),
        "extra values are dropped"
    );
}
