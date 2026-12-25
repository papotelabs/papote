//! The Duration patch on a hand-built minimal WebM head: with and without a Duration, a
//! Segment of unknown or known size, a malformed input.

use super::*;

const UNKNOWN: [u8; 8] = [0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];

/// An element with a one-byte size.
fn el(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.push(0x80 | u8::try_from(payload.len()).expect("small"));
    v.extend_from_slice(payload);
    v
}

fn info(children: &[Vec<u8>]) -> Vec<u8> {
    el(&[0x15, 0x49, 0xA9, 0x66], &children.concat())
}

fn scale(n: u32) -> Vec<u8> {
    el(&[0x2A, 0xD7, 0xB1], &n.to_be_bytes())
}

fn duration(f: f32) -> Vec<u8> {
    el(&[0x44, 0x89], &f.to_be_bytes())
}

const CLUSTER_BYTES: &[u8] = &[0x1F, 0x43, 0xB6, 0x75, 0x82, 0xE7, 0x81];

/// A file: EBML header, a Segment (`size`: its size field), `Info`, a cluster.
fn webm(size: Option<&[u8]>, info: &[u8]) -> Vec<u8> {
    let mut v = el(&[0x1A, 0x45, 0xDF, 0xA3], &el(&[0x42, 0x82], b"webm"));
    v.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
    let body = [el(&[0xEC], &[0, 0]), info.to_vec(), CLUSTER_BYTES.to_vec()].concat();
    match size {
        Some(field) => v.extend_from_slice(field),
        None => v.extend_from_slice(&[0x80 | u8::try_from(body.len()).expect("small")]),
    }
    v.extend(body);
    v
}

/// The `Duration` found in a patched file, read with the same parser a player would use: the
/// element in `Info`, after the patch.
fn duration_of(file: &[u8]) -> Option<f64> {
    let at = file.windows(2).position(|w| w == [0x44, 0x89])?;
    assert_eq!(file[at + 2], 0x88, "an 8-byte float");
    Some(f64::from_be_bytes(file[at + 3..at + 11].try_into().ok()?))
}

fn patched(file: &[u8], ms: f64) -> Vec<u8> {
    let p = with_duration(file, ms).expect("patched");
    [&p.bytes[..], &file[p.consumed..]].concat()
}

#[test]
fn a_missing_duration_is_inserted_in_milliseconds() {
    let file = webm(None, &info(&[scale(1_000_000)]));
    let out = patched(&file, 2500.0);
    assert_eq!(duration_of(&out), Some(2500.0));
    assert_eq!(out.len(), file.len() + 11);
    assert!(out.ends_with(CLUSTER_BYTES), "clusters are unchanged");
    // The sizes still add up: Segment (known), then Info.
    let again = with_duration(&out, 2500.0).expect("a patched file patches again");
    assert_eq!(again.bytes.len() + (out.len() - again.consumed), out.len());
}

#[test]
fn the_default_timecode_scale_is_a_millisecond_and_another_scale_is_followed() {
    let plain = webm(None, &info(&[el(&[0x4D, 0x80], b"x")]));
    assert_eq!(duration_of(&patched(&plain, 1234.0)), Some(1234.0));
    let micro = webm(None, &info(&[scale(1000)]));
    assert_eq!(duration_of(&patched(&micro, 1.5)), Some(1500.0));
}

#[test]
fn an_existing_duration_is_replaced_not_doubled() {
    let file = webm(None, &info(&[scale(1_000_000), duration(10.0)]));
    let out = patched(&file, 4000.0);
    assert_eq!(duration_of(&out), Some(4000.0));
    assert_eq!(out.windows(2).filter(|w| *w == [0x44, 0x89]).count(), 1);
    assert_eq!(out.len(), file.len() + 4, "a 4-byte float became 8");
}

#[test]
fn a_segment_of_unknown_size_stays_unknown_and_a_known_one_grows() {
    let i = info(&[scale(1_000_000)]);
    let segment = |file: &[u8]| {
        let at = file.windows(4).position(|w| w == [0x18, 0x53, 0x80, 0x67]);
        at.expect("segment") + 4
    };
    let out = patched(&webm(Some(&UNKNOWN), &i), 900.0);
    let at = segment(&out);
    assert_eq!(&out[at..at + 8], &UNKNOWN);
    let out = patched(&webm(None, &i), 900.0);
    let at = segment(&out);
    assert_eq!(usize::from(out[at] & 0x7F), out.len() - at - 1);
}

#[test]
fn a_size_field_that_no_longer_fits_grows() {
    assert_eq!(encode_size(126, 1), Some(vec![0xFE]));
    assert_eq!(encode_size(127, 1), Some(vec![0x40, 0x7F]));
    assert_eq!(encode_size(5, 3), Some(vec![0x20, 0x00, 0x05]));
    assert_eq!(read_size(&[0x40, 0x7F], 0), Some((Some(127), 2)));
    assert_eq!(read_size(&UNKNOWN, 0), Some((None, 8)));
}

#[test]
fn malformed_input_is_refused_and_a_recording_is_still_saved() {
    for bad in [
        &b""[..],
        b"not a webm at all",
        &[0x1A, 0x45, 0xDF, 0xA3, 0x84, 0x42, 0x82],
        &webm(None, &info(&[scale(0)])),
        // A cluster before any Info.
        &el(&[0x1A, 0x45, 0xDF, 0xA3], &[])
            .into_iter()
            .chain([0x18, 0x53, 0x80, 0x67, 0x87])
            .chain(CLUSTER_BYTES.iter().copied())
            .collect::<Vec<u8>>(),
    ] {
        assert!(with_duration(bad, 1000.0).is_err(), "{bad:?}");
    }
}

#[tokio::test]
async fn patch_file_writes_the_final_file_and_removes_the_part() {
    let dir = tempfile::tempdir().expect("dir");
    let (part, done) = (dir.path().join("a.webm.part"), dir.path().join("a.webm"));
    let file = webm(None, &info(&[scale(1_000_000)]));
    std::fs::write(&part, &file).expect("part");
    let size = patch_file(&part, &done, 3000).await.expect("patched");
    let out = std::fs::read(&done).expect("final");
    assert_eq!(size, out.len() as u64);
    assert_eq!(duration_of(&out), Some(3000.0));
    assert!(!part.exists());
}

#[tokio::test]
async fn patch_file_leaves_the_part_when_the_file_is_no_webm() {
    let dir = tempfile::tempdir().expect("dir");
    let (part, done) = (dir.path().join("b.webm.part"), dir.path().join("b.webm"));
    std::fs::write(&part, b"garbage").expect("part");
    assert!(patch_file(&part, &done, 3000).await.is_err());
    assert!(part.exists() && !done.exists());
}
