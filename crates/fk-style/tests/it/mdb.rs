use fk_style::parse_mdb;

use crate::support;

/// An `FNRP` record: tempo, meter, then tagged fields.
fn record(tempo_us: u32, beats: u8, unit: u8, fields: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut data = tempo_us.to_be_bytes()[1..].to_vec();
    data.extend([beats, unit]);
    for (tag, text) in fields {
        data.extend(support::chunk(tag, text));
    }
    support::chunk(b"FNRP", &data)
}

fn with_mdb(body: Vec<u8>) -> Vec<u8> {
    support::style(&support::head(), &[(*b"FNRc", body)])
}

#[test]
fn reads_titles_genres_keywords_tempo_and_meter() {
    let body = [
        record(
            500_000,
            4,
            4,
            &[
                (b"Mnam", b"Blue Night   "),
                (b"Gnam", b"Jazz"),
                (b"Kwd1", b"slow"),
                (b"Kwd2", b""),
            ],
        ),
        record(
            400_000,
            3,
            4,
            &[(b"Mnam", b"Waltz\0\0"), (b"Gnam", b"Ballroom")],
        ),
    ]
    .concat();
    let songs = parse_mdb(&with_mdb(body));
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].title, "Blue Night");
    assert_eq!(songs[0].genre, "Jazz");
    assert_eq!(songs[0].keywords, ["slow".to_owned(), String::new()]);
    assert_eq!(songs[0].tempo_bpm, Some(120.0));
    assert_eq!(songs[0].time_signature, Some((4, 4)));
    assert_eq!(songs[1].title, "Waltz");
    assert_eq!(songs[1].time_signature, Some((3, 4)));
}

#[test]
fn latin1_titles_and_no_chunk() {
    let body = record(500_000, 4, 4, &[(b"Mnam", b"Caf\xe9")]);
    assert_eq!(parse_mdb(&with_mdb(body))[0].title, "Café");
    assert!(parse_mdb(&support::style(&support::head(), &[])).is_empty());
}

#[test]
fn bad_lengths_keep_what_was_read() {
    let mut body = record(500_000, 4, 4, &[(b"Mnam", b"One")]);
    body.extend(b"FNRP\xff\xff\xff\xff\x07");
    let songs = parse_mdb(&with_mdb(body));
    assert_eq!(
        songs.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
        ["One"]
    );
    // Tempo 0 and meter 0 are unknown, not a division by zero.
    let zero = record(0, 0, 0, &[(b"Mnam", b"Z")]);
    let s = &parse_mdb(&with_mdb(zero))[0];
    assert_eq!((s.tempo_bpm, s.time_signature), (None, None));
}

#[test]
fn found_after_other_chunks_and_after_a_bad_one() {
    let body = record(500_000, 4, 4, &[(b"Mnam", b"After")]);
    let s = support::style(
        &support::head(),
        &[(*b"OTSc", vec![1, 2, 3]), (*b"FNRc", body.clone())],
    );
    assert_eq!(parse_mdb(&s)[0].title, "After");
    // A chunk with an unprintable tag stops the walk: the chunk is still found.
    let s = support::style(
        &support::head(),
        &[(*b"\x01\x02\x03\x04", vec![9]), (*b"FNRc", body)],
    );
    assert_eq!(parse_mdb(&s)[0].title, "After");
}
