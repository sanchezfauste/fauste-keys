use fk_model::control::{ActionState, ControlAction, default_shortcuts};
use fk_model::setlist::{Setlist, SetlistEntry, setlist_file_name};

#[test]
fn round_trip_and_defaults() {
    let s: Setlist = serde_json::from_str("{}").unwrap();
    assert!(s.name.is_empty() && s.entries.is_empty());
    let mut s = Setlist::new("Friday");
    assert_eq!(s.file, "Friday.json");
    s.entries.push(SetlistEntry {
        bank: "Gig".to_owned(),
        slot: 2,
        note: "Capo 2".to_owned(),
        ..SetlistEntry::default()
    });
    let text = serde_json::to_string(&s).unwrap();
    assert!(!text.contains("Friday.json"), "{text}");
    let back: Setlist = serde_json::from_str(&text).unwrap();
    assert_eq!(back.entries, s.entries);
    assert_eq!(back.name, "Friday");
}

#[test]
fn file_names_are_safe() {
    assert_eq!(setlist_file_name("Gig: 12/24"), "Gig_ 12_24.json");
    assert_eq!(setlist_file_name(""), "setlist.json");
}

#[test]
fn actions_and_keys() {
    let s = ActionState {
        tempo: 12_000,
        accompaniment: true,
        sync_start: false,
        sync_stop: false,
    };
    for a in [
        ControlAction::SetlistNext,
        ControlAction::SetlistPrevious,
        ControlAction::SetlistSelect(3),
        ControlAction::StageMode,
    ] {
        assert_eq!(a.request(&s), None);
    }
    let keys = default_shortcuts();
    let key = |a| keys.iter().find(|s| s.action == a).map(|s| s.key.as_str());
    assert_eq!(key(ControlAction::StageMode), Some("F11"));
    assert_eq!(key(ControlAction::SetlistNext), Some("Period"));
    assert_eq!(key(ControlAction::SetlistPrevious), Some("Comma"));
}

#[test]
fn settings_defaults() {
    let c = fk_model::config::Config::default();
    assert!(!c.ui.stage_mode);
    assert!(c.setlists.active.is_empty());
}

#[test]
fn an_entry_without_text_loads_with_an_empty_one() {
    let e: fk_model::setlist::SetlistEntry =
        serde_json::from_str(r#"{"bank":"Gig","slot":1,"note":"Opener"}"#).expect("loads");
    assert!(e.text.is_empty());
    let with: fk_model::setlist::SetlistEntry =
        serde_json::from_str(r#"{"bank":"Gig","text":"Verse: C G\nChorus: F"}"#).expect("loads");
    assert_eq!(with.text, "Verse: C G\nChorus: F");
}
