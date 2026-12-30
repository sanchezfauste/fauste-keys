#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The locale registry, language negotiation and the parity of every
//! locale file with the en-US source.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use fk_app::i18n::{I18n, LOCALES, Locale, locale, negotiate, resolve};
use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};

/// The variables a pattern uses, selectors included.
fn pattern_vars(pattern: &Pattern<&str>, out: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            expression_vars(expression, out);
        }
    }
}

fn expression_vars(expression: &Expression<&str>, out: &mut BTreeSet<String>) {
    match expression {
        Expression::Select { selector, variants } => {
            inline_vars(selector, out);
            for v in variants {
                pattern_vars(&v.value, out);
            }
        }
        Expression::Inline(inline) => inline_vars(inline, out),
    }
}

fn inline_vars(inline: &InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match inline {
        InlineExpression::VariableReference { id } => {
            out.insert(format!("${}", id.name));
        }
        InlineExpression::MessageReference { id, .. } => {
            out.insert(id.name.to_owned());
        }
        InlineExpression::TermReference { id, arguments, .. } => {
            out.insert(format!("-{}", id.name));
            for a in arguments.iter().flat_map(|a| &a.positional) {
                inline_vars(a, out);
            }
        }
        InlineExpression::FunctionReference { arguments, .. } => {
            for a in &arguments.positional {
                inline_vars(a, out);
            }
            for a in &arguments.named {
                inline_vars(&a.value, out);
            }
        }
        InlineExpression::Placeable { expression } => expression_vars(expression, out),
        InlineExpression::StringLiteral { .. } | InlineExpression::NumberLiteral { .. } => {}
    }
}

/// Every message of a source with the variables (and references) it uses.
/// A source that does not parse cleanly fails.
fn messages(name: &str, source: &str) -> BTreeMap<String, BTreeSet<String>> {
    let resource = fluent_syntax::parser::parse(source)
        .unwrap_or_else(|(_, errors)| panic!("{name} does not parse: {errors:?}"));
    let mut out = BTreeMap::new();
    for entry in &resource.body {
        match entry {
            Entry::Message(m) => {
                let mut vars = BTreeSet::new();
                if let Some(value) = &m.value {
                    pattern_vars(value, &mut vars);
                }
                for a in &m.attributes {
                    pattern_vars(&a.value, &mut vars);
                }
                out.insert(m.id.name.to_owned(), vars);
            }
            Entry::Junk { content } => panic!("{name} has junk: {content:?}"),
            _ => {}
        }
    }
    out
}

/// What differs between a translation and the source: missing and unknown
/// ids, and messages whose variables differ.
fn parity(source: &str, name: &str, translation: &str) -> Vec<String> {
    let en = messages("en-US", source);
    let other = messages(name, translation);
    let mut problems = Vec::new();
    for id in en.keys().filter(|id| !other.contains_key(*id)) {
        problems.push(format!("{name}: missing {id}"));
    }
    for id in other.keys().filter(|id| !en.contains_key(*id)) {
        problems.push(format!("{name}: unknown {id}"));
    }
    for (id, vars) in &en {
        if let Some(theirs) = other.get(id)
            && theirs != vars
        {
            problems.push(format!("{name}: {id} uses {theirs:?}, en-US uses {vars:?}"));
        }
    }
    problems
}

fn english() -> &'static Locale {
    locale("en-US").expect("en-US is registered")
}

#[test]
fn every_locale_defines_exactly_the_english_messages_and_variables() {
    let en = english();
    assert!(!messages("en-US", en.source).is_empty());
    let problems: Vec<String> = LOCALES
        .iter()
        .flat_map(|l| parity(en.source, l.tag, l.source))
        .collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_parity_check_catches_a_broken_placeable() {
    let en = "a = { $count } tracks\nb = Hi { $name }\n";
    assert!(parity(en, "xx", "a = { $count } pistas\nb = Hola { $name }\n").is_empty());
    // A misspelt variable.
    assert!(!parity(en, "xx", "a = { $cuont } pistas\nb = Hola { $name }\n").is_empty());
    // A variable turned into a message reference.
    assert!(!parity(en, "xx", "a = { count } pistas\nb = Hola { $name }\n").is_empty());
    // A missing id.
    assert!(!parity(en, "xx", "a = { $count } pistas\n").is_empty());
}

#[test]
#[should_panic(expected = "does not parse")]
fn the_parity_check_catches_an_unclosed_placeable() {
    parity("a = { $count } tracks\n", "xx", "a = { $count pistas\n");
}

#[test]
fn every_locale_file_is_registered_and_every_registered_locale_has_one() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let on_disk: BTreeSet<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().join("main.ftl").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let registered: BTreeSet<String> = LOCALES.iter().map(|l| l.tag.to_owned()).collect();
    assert_eq!(on_disk, registered);
    for l in LOCALES {
        let file = std::fs::read_to_string(dir.join(l.tag).join("main.ftl")).unwrap();
        assert_eq!(file, l.source, "{} embeds its own file", l.tag);
    }
}

#[test]
fn the_registry_lists_english_first_then_by_own_name() {
    assert_eq!(LOCALES.first().map(|l| l.tag), Some("en-US"));
    let names: Vec<&str> = LOCALES.iter().skip(1).map(|l| l.name).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    assert_eq!(locale("en-US").map(|l| l.name), Some("English"));
    assert_eq!(locale("es-ES").map(|l| l.name), Some("Español"));
}

#[test]
fn spanish_is_used_when_requested() {
    assert_eq!(I18n::new(Some("es-ES")).tr("app-name"), "Fauste Keys");
    assert_eq!(I18n::new(Some("es-AR")).lang(), "es-ES");
    let n = fk_engine::snapshot::Notice {
        file: "x.txt".into(),
        error: fk_engine::loader::LoadError::NotASoundFile,
    };
    assert_eq!(
        fk_app::i18n::notice_text(&I18n::new(Some("es")), &n),
        "x.txt: no es un archivo de sonido (SF2, SF3 o SFZ)"
    );
}

#[test]
fn unknown_language_falls_back_to_english() {
    assert_eq!(resolve(Some("ja-JP"), Some("ja_JP.UTF-8")).tag, "en-US");
    assert_eq!(negotiate("pt-BR", ["en-US", "es-ES"]), None);
}

#[test]
fn a_missing_key_shows_the_key() {
    assert_eq!(I18n::new(Some("es-ES")).tr("no-such-key"), "no-such-key");
}

#[test]
fn notices_are_localised() {
    use fk_app::i18n::notice_text;
    use fk_engine::loader::LoadError;
    use fk_engine::snapshot::Notice;
    let big = Notice {
        file: "Big.sf2".into(),
        error: LoadError::TooLarge { limit: 64 << 20 },
    };
    let es = notice_text(&I18n::new(Some("es-ES")), &big);
    assert!(es.contains("Big.sf2"), "{es}");
    assert!(es.contains("64"), "{es}");
    assert!(es.contains("MiB"), "{es}");
    assert!(!es.contains("larger"), "{es}");
    let en = notice_text(&I18n::new(Some("en-US")), &big);
    assert_ne!(en, es);
    let bad = Notice {
        file: "a.sty".into(),
        error: LoadError::Invalid("unexpected end of file".into()),
    };
    let es = notice_text(&I18n::new(Some("es-ES")), &bad);
    // The parser's own words stay, after a translated lead.
    assert!(es.contains("unexpected end of file"), "{es}");
    assert!(es.contains("a.sty"), "{es}");
}

#[test]
fn every_load_error_has_its_own_words() {
    use fk_app::i18n::notice_text;
    use fk_engine::loader::LoadError;
    use fk_engine::snapshot::Notice;
    let es = I18n::new(Some("es-ES"));
    let say = |error| {
        notice_text(
            &es,
            &Notice {
                file: "f".into(),
                error,
            },
        )
    };
    assert!(say(LoadError::OverMemory { limit: 64 << 20 }).contains("memoria"));
    assert!(say(LoadError::OverMemory { limit: 64 << 20 }).contains("64"));
    assert_eq!(say(LoadError::NotFound), "f: no existe");
    assert_eq!(
        say(LoadError::PermissionDenied),
        "f: no hay permiso para leerlo"
    );
    assert!(say(LoadError::Damaged).contains("dañado"));
}

#[test]
fn every_action_has_a_name() {
    use fk_app::ui::format::action_name;
    use fk_model::control::ControlAction as A;
    use fk_model::section::Variation as V;
    let mut all = vec![
        A::StartStop,
        A::SyncStart,
        A::SyncStop,
        A::NextVariation,
        A::Fill,
        A::Break,
        A::TapTempo,
        A::TempoUp,
        A::TempoDown,
        A::TransposeUp,
        A::TransposeDown,
        A::Accompaniment,
        A::Panic,
    ];
    for v in [V::A, V::B, V::C, V::D] {
        all.extend([A::Variation(v), A::Intro(v), A::Ending(v)]);
    }
    all.extend((0..8).map(A::ToggleMute));
    all.extend([V::A, V::B, V::C, V::D].map(A::FillTo));
    all.push(A::AutoFill);
    all.extend([A::ChordRecord, A::ChordLoop, A::RestartSection]);
    all.extend([0, 1, 3].map(A::PartVolume));
    all.extend((0..8).map(A::StyleVolume));
    all.extend((0..16).map(A::SongVolume));
    for lang in ["en-US", "es-ES"] {
        let t = I18n::new(Some(lang));
        let mut seen = std::collections::HashSet::new();
        for a in &all {
            let name = action_name(&t, *a);
            assert!(
                !name.is_empty() && !name.contains('{'),
                "{lang} {a:?}: {name}"
            );
            assert!(seen.insert(name.clone()), "{lang}: {name} twice");
        }
    }
    let en = I18n::new(Some("en-US"));
    assert_eq!(action_name(&en, A::Variation(V::B)), "Main B");
    assert_eq!(action_name(&en, A::Intro(V::A)), "Intro 1");
    assert_eq!(action_name(&en, A::FillTo(V::C)), "Fill C");
    assert_eq!(action_name(&en, A::AutoFill), "Auto fill");
    assert_eq!(action_name(&en, A::ToggleMute(2)), "Mute Bass");
    assert_eq!(action_name(&en, A::StyleVolume(2)), "Style Bass volume");
    assert_eq!(action_name(&en, A::PartVolume(3)), "Left volume");
    assert_eq!(action_name(&en, A::SongVolume(0)), "Song channel 1 volume");
    let bindable = fk_app::ui::format::bindable_actions();
    assert!(bindable.contains(&A::StyleVolume(7)));
    assert!(bindable.contains(&A::FillTo(V::D)));
    assert!(bindable.contains(&A::AutoFill));
    assert!(bindable.contains(&A::ChordRecord));
    assert!(bindable.contains(&A::ChordLoop));
    assert!(bindable.contains(&A::RestartSection));
    assert!(bindable.contains(&A::SongVolume(15)));
    assert!(bindable.contains(&A::PartVolume(0)));
    assert!(
        !bindable.contains(&A::PartVolume(2)),
        "Right 3 is not shown"
    );
}
