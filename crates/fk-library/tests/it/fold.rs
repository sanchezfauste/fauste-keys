use fk_library::fold;

#[test]
fn folds_case_accents_and_punctuation() {
    assert_eq!(fold("  Café  Olé! "), "cafe ole");
    assert_eq!(fold("Straße_100%"), "strasse 100");
    assert_eq!(fold("ÑANDÚ Æon Øre"), "nandu aeon ore");
    assert_eq!(fold(""), "");
}
