use std::collections::HashMap;

use fk_synth::sfz::{SfzRegion, SfzWarning, parse_sfz};
use proptest::prelude::*;

const MAX: u64 = 1 << 20;

fn parse(text: &str) -> fk_synth::sfz::SfzText {
    parse_sfz(text, &mut |_| None, MAX)
}

fn get<'a>(r: &'a SfzRegion, name: &str) -> Option<&'a str> {
    r.opcodes
        .iter()
        .rev()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn inheritance_global_master_group_region() {
    let t = parse(
        "<global> volume=-1 pan=1 tune=1\n\
         <master> pan=2 transpose=2\n\
         <group> tune=3 lokey=3\n\
         <region> sample=a.wav lokey=4\n\
         <region> sample=b.wav\n\
         <group> hikey=5\n\
         <region> sample=c.wav\n\
         <master>\n\
         <region> sample=d.wav\n",
    );
    let r = &t.regions;
    assert_eq!(r.len(), 4);
    assert_eq!(
        [
            get(&r[0], "volume"),
            get(&r[0], "pan"),
            get(&r[0], "tune"),
            get(&r[0], "lokey")
        ],
        [Some("-1"), Some("2"), Some("3"), Some("4")]
    );
    assert_eq!(get(&r[1], "lokey"), Some("3"));
    assert_eq!(
        [
            get(&r[2], "lokey"),
            get(&r[2], "hikey"),
            get(&r[2], "transpose")
        ],
        [None, Some("5"), Some("2")]
    );
    assert_eq!(
        [
            get(&r[3], "transpose"),
            get(&r[3], "hikey"),
            get(&r[3], "pan")
        ],
        [None, None, Some("1")]
    );
    assert!(
        r[0].opcodes.iter().filter(|(n, _)| n == "pan").count() == 1,
        "later wins, once"
    );
}

#[test]
fn values_with_spaces_and_comments() {
    let t = parse(
        "<region> sample=Piano C4 soft.wav pan=-10 // note\n/* a\n <region> sample=x.wav\n */<region>sample=y.wav key=c4",
    );
    assert_eq!(t.regions.len(), 2);
    assert_eq!(get(&t.regions[0], "sample"), Some("Piano C4 soft.wav"));
    assert_eq!(get(&t.regions[0], "pan"), Some("-10"));
    assert_eq!(get(&t.regions[1], "sample"), Some("y.wav"));
    assert_eq!(get(&t.regions[1], "key"), Some("c4"));
}

#[test]
fn defines_are_substituted() {
    let t = parse("#define $KEY 60\n#define $KEYS 72\n<region> key=$KEY hikey=$KEYS lokey=$X");
    let r = &t.regions[0];
    assert_eq!(
        [get(r, "key"), get(r, "hikey"), get(r, "lokey")],
        [Some("60"), Some("72"), Some("$X")]
    );
}

#[test]
fn includes_are_read_in_place() {
    let files: HashMap<&str, &str> = [
        ("a.sfz", "<region> sample=a.wav"),
        ("sub/b.sfz", "<region> sample=b.wav\n#include \"a.sfz\""),
    ]
    .into();
    let mut read = |p: &str| files.get(p).map(|s| s.to_string());
    let t = parse_sfz(
        "<region> sample=0.wav\n#include \"sub/b.sfz\"\n<region> sample=z.wav",
        &mut read,
        MAX,
    );
    let samples: Vec<_> = t.regions.iter().filter_map(|r| get(r, "sample")).collect();
    assert_eq!(samples, ["0.wav", "b.wav", "a.wav", "z.wav"]);
    let t = parse_sfz("#include \"missing.sfz\"", &mut read, MAX);
    assert_eq!(
        t.warnings,
        vec![SfzWarning::IncludeMissing("missing.sfz".into())]
    );
}

#[test]
fn include_cycles_and_depth_stop() {
    let mut me = |_: &str| Some("<region> sample=r.wav\n#include \"self.sfz\"".to_string());
    let t = parse_sfz("#include \"self.sfz\"", &mut me, MAX);
    assert!(
        t.warnings
            .contains(&SfzWarning::IncludeTooDeep("self.sfz".into())),
        "{:?}",
        t.warnings
    );
    assert_eq!(t.regions.len(), 16, "the levels read are kept");

    let big = "<region> sample=a.wav\n".repeat(1000);
    let mut rd = |_: &str| Some(big.clone());
    let t = parse_sfz(
        "#include \"x\"\n#include \"x\"",
        &mut rd,
        (big.len() + 100) as u64,
    );
    assert!(t.warnings.contains(&SfzWarning::TooLarge));
    assert_eq!(
        t.regions.len(),
        1000,
        "the first include fits, the second does not"
    );
}

#[test]
fn control_opcodes_are_kept() {
    let t = parse("<control> default_path=Samples\\Piano\\ <region> sample=a.wav");
    assert_eq!(
        t.control,
        vec![("default_path".to_string(), "Samples\\Piano\\".to_string())]
    );
    assert_eq!(get(&t.regions[0], "default_path"), Some("Samples\\Piano\\"));
}

#[test]
fn unknown_headers_and_bad_lines_are_reported() {
    let t = parse("<curve> v000=0\n<region> sample=a.wav\nthis is not sfz\n");
    assert!(
        t.warnings
            .contains(&SfzWarning::UnknownHeader("curve".into()))
    );
    assert!(t.warnings.contains(&SfzWarning::BadLine(3)));
    assert_eq!(t.regions.len(), 1);
    assert_eq!(
        t.regions[0].opcodes.len(),
        1,
        "the curve's opcodes are not the region's"
    );
}

proptest! {
    #[test]
    fn parser_is_total(text in "\\PC{0,400}") {
        let _ = parse_sfz(&text, &mut |_| Some(text.clone()), 4096);
    }

    #[test]
    fn mutated_files_do_not_panic(cut in 0usize..200, junk in "[<>=$#/*\"a-z ]{0,20}") {
        let base = "#define $A 60\n<global> volume=-3\n<group> lokey=$A /* c */ <region> sample=a b.wav // x\n#include \"y\"";
        let at = cut.min(base.len());
        let at = (0..=at).rev().find(|&i| base.is_char_boundary(i)).unwrap_or(0);
        let text = format!("{}{}{}", &base[..at], junk, &base[at..]);
        let _ = parse_sfz(&text, &mut |_| Some(text.clone()), 1 << 16);
    }
}

#[test]
fn inherited_opcodes_are_bounded() {
    let global: String = (0..100).map(|i| format!("a{i}=1 ")).collect();
    let text = format!("<global> {global}\n{}", "<region>".repeat(300));
    assert!(text.len() < 4096);
    let t = parse_sfz(&text, &mut |_| None, 4096);
    assert!(t.warnings.contains(&SfzWarning::TooLarge));
    let stored: usize = t.regions.iter().map(|r| r.opcodes.len()).sum();
    assert!(stored <= 1024 && !t.regions.is_empty(), "{stored}");
}

fn stored_bytes(t: &fk_synth::sfz::SfzText) -> usize {
    t.regions
        .iter()
        .flat_map(|r| &r.opcodes)
        .map(|(n, v)| n.len() + v.len())
        .sum()
}

#[test]
fn inheritance_is_bounded_in_bytes() {
    let text = format!(
        "<global> sample={}\n{}",
        "x".repeat(10_000),
        "<region>".repeat(1000)
    );
    let max = 64 * 1024;
    assert!(text.len() < max);
    let t = parse_sfz(&text, &mut |_| None, max as u64);
    assert!(t.warnings.contains(&SfzWarning::TooLarge));
    assert!(stored_bytes(&t) <= 4 * max, "{}", stored_bytes(&t));
}

#[test]
fn defines_are_bounded_in_bytes() {
    let text = format!(
        "#define $A {}\n<region> sample={}",
        "x".repeat(10_000),
        "$A".repeat(1000)
    );
    let max = 64 * 1024;
    let t = parse_sfz(&text, &mut |_| None, max as u64);
    assert!(t.warnings.contains(&SfzWarning::TooLarge));
    assert!(stored_bytes(&t) <= 4 * max, "{}", stored_bytes(&t));
}

#[test]
fn many_distinct_warnings_parse_in_linear_time() {
    let text: String = (0..60_000).map(|i| format!("<h{i}>")).collect();
    let t0 = std::time::Instant::now();
    let t = parse_sfz(&text, &mut |_| None, 1 << 24);
    assert_eq!(t.warnings.len(), 60_000);
    assert!(t0.elapsed().as_secs_f32() < 2.0, "{:?}", t0.elapsed());
}
