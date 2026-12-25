// The handler `evidence`, the base64 it answers with and the checks on the path. A child of
// plugin_tests.rs, which holds the fixture.
use super::*;
use crate::evidence::{MAX_IMAGE, base64, mime_of};

fn decode(text: &str) -> Vec<u8> {
    let value = |c: char| match c {
        'A'..='Z' => c as u32 - 'A' as u32,
        'a'..='z' => c as u32 - 'a' as u32 + 26,
        '0'..='9' => c as u32 - '0' as u32 + 52,
        '+' => 62,
        '/' => 63,
        other => panic!("not base64: {other:?}"),
    };
    let mut bytes = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    assert_eq!(chars.len() % 4, 0, "{text}");
    for group in chars.chunks(4) {
        let pad = group.iter().filter(|c| **c == '=').count();
        let n = group[..4 - pad]
            .iter()
            .fold(0u32, |n, c| n << 6 | value(*c))
            << (6 * pad);
        let all = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        bytes.extend_from_slice(&all[..3 - pad]);
    }
    bytes
}

fn put(f: &Fixture, path: &str, bytes: &[u8]) {
    let file = f.qa_dir().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, bytes).unwrap();
}

#[test]
fn base64_matches_the_rfc_4648_vectors() {
    let vectors = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    for (plain, encoded) in vectors {
        assert_eq!(base64(plain.as_bytes()), encoded, "{plain:?}");
    }
}

#[test]
fn base64_has_the_right_length_and_alphabet_and_decodes_back() {
    let all: Vec<u8> = (0..=255).collect();
    for len in 0..=all.len().min(300) {
        let bytes = &all[..len];
        let text = base64(bytes);
        assert_eq!(text.len(), len.div_ceil(3) * 4, "{len}");
        assert!(
            text.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
        );
        assert_eq!(decode(&text), bytes, "{len}");
    }
    assert_eq!(base64(&[0, 0, 0]), "AAAA");
    assert_eq!(base64(&[0xff, 0xff, 0xff]), "////");
    assert_eq!(base64(&[0xff]), "/w==");
    assert_eq!(base64(&[0xfb]), "+w==");
    assert_eq!(base64(&[0x00, 0x10, 0x83]), "ABCD");
}

#[test]
fn the_mime_comes_from_the_extension_alone() {
    for (path, mime) in [
        ("a.png", "image/png"),
        ("a.PNG", "image/png"),
        ("a.jpg", "image/jpeg"),
        ("a.JPG", "image/jpeg"),
        ("a.jpeg", "image/jpeg"),
        ("a.webp", "image/webp"),
        ("a.gif", "image/gif"),
        ("dir.v2/a.b.png", "image/png"),
        ("runs/r1a/rec.webm", "video/webm"),
        ("rec.WEBM", "video/webm"),
    ] {
        assert_eq!(mime_of(path), Some(mime), "{path}");
    }
    for path in [
        "a.svg",
        "a.mkv",
        "a.mp4",
        "a.png.txt",
        "a.pngx",
        "a",
        "png",
        "a.",
        "a.png/b",
    ] {
        assert_eq!(mime_of(path), None, "{path}");
    }
}

#[test]
fn each_image_kind_is_answered_with_its_mime_and_its_bytes() {
    let mut f = fixture();
    let bytes: Vec<u8> = (0..=255).collect();
    for (name, mime) in [
        ("a.png", "image/png"),
        ("b.JPG", "image/jpeg"),
        ("c.jpeg", "image/jpeg"),
        ("d.webp", "image/webp"),
        ("e.gif", "image/gif"),
    ] {
        put(&f, &format!("runs/r1a/{name}"), &bytes);
        let answer = f.result("evidence", json!({ "path": format!("runs/r1a/{name}") }));
        assert_eq!(answer["mime"], mime, "{name}");
        assert_eq!(decode(answer["data"].as_str().unwrap()), bytes, "{name}");
    }
}

#[test]
fn a_webm_recording_is_answered_as_video_webm_with_its_bytes() {
    let mut f = fixture();
    let bytes: Vec<u8> = (0..=255).rev().collect();
    put(&f, "runs/r1a/rec.webm", &bytes);
    let answer = f.result("evidence", json!({ "path": "runs/r1a/rec.webm" }));
    assert_eq!(answer["mime"], "video/webm");
    assert_eq!(decode(answer["data"].as_str().unwrap()), bytes);
}

#[test]
fn a_webm_over_the_cap_or_outside_the_folder_is_refused() {
    let mut f = fixture();
    put(&f, "runs/r1a/big.webm", &vec![1u8; MAX_IMAGE as usize + 1]);
    let why = f.error("evidence", json!({ "path": "runs/r1a/big.webm" }));
    assert!(why.contains("at most 2621440"), "{why}");
    for path in [
        "../rec.webm",
        "/tmp/rec.webm",
        "runs/../../rec.webm",
        "runs\\r1a\\rec.webm",
    ] {
        let error = f.error("evidence", json!({ "path": path }));
        assert!(error.contains("The evidence path"), "{path:?}: {error}");
    }
    assert!(
        f.error("evidence", json!({ "path": "runs/r1a/none.webm" }))
            .contains("does not exist")
    );
}

#[test]
fn an_empty_image_is_answered_with_empty_data() {
    let mut f = fixture();
    put(&f, "runs/r1a/empty.png", b"");
    let answer = f.result("evidence", json!({ "path": "runs/r1a/empty.png" }));
    assert_eq!(answer, json!({ "mime": "image/png", "data": "" }));
}

#[test]
fn a_path_with_spaces_and_unicode_is_read() {
    let mut f = fixture();
    put(&f, "runs/r 1/é shot.png", b"foobar");
    let answer = f.result("evidence", json!({ "path": "runs/r 1/é shot.png" }));
    assert_eq!(answer["data"], "Zm9vYmFy");
}

#[test]
fn a_file_that_is_not_an_image_is_refused_whatever_it_holds() {
    let mut f = fixture();
    for name in [
        "x.svg",
        "x.mkv",
        "x.mp4",
        "x.txt",
        "x",
        "x.png.txt",
        "findings.json",
    ] {
        put(&f, &format!("runs/r1a/{name}"), b"foo");
        let why = f.error("evidence", json!({ "path": format!("runs/r1a/{name}") }));
        assert!(why.contains("not an image"), "{name}: {why}");
    }
    put(&f, "findings.json", b"{}");
    assert!(
        f.error("evidence", json!({ "path": "findings.json" }))
            .contains("not an image")
    );
}

#[test]
fn the_size_cap_is_the_ui_image_limit_and_the_error_says_both_sizes() {
    assert_eq!(MAX_IMAGE, 2_621_440);
    let mut f = fixture();
    put(&f, "runs/r1a/edge.png", &vec![1u8; MAX_IMAGE as usize]);
    put(&f, "runs/r1a/big.png", &vec![1u8; MAX_IMAGE as usize + 1]);
    assert_eq!(
        f.result("evidence", json!({ "path": "runs/r1a/edge.png" }))["mime"],
        "image/png"
    );
    let why = f.error("evidence", json!({ "path": "runs/r1a/big.png" }));
    assert!(
        why.contains("2621441 bytes") && why.contains("at most 2621440"),
        "{why}"
    );
    assert!(why.contains(".papote/qa/runs/r1a/big.png"), "{why}");
}

#[test]
fn a_missing_file_or_a_folder_does_not_exist() {
    let mut f = fixture();
    std::fs::create_dir_all(f.qa_dir().join("runs/r1a/dir.png")).unwrap();
    for path in ["runs/r1a/none.png", "runs/r1a/dir.png", "nothing/none.gif"] {
        let why = f.error("evidence", json!({ "path": path }));
        assert!(why.contains("does not exist"), "{path}: {why}");
    }
}

#[test]
fn a_path_that_could_leave_the_qa_folder_is_refused_before_anything_is_read() {
    let mut f = fixture();
    put(&f, "secret.png", b"foo");
    let cases = [
        ("", "is empty"),
        ("/etc/a.png", "is absolute"),
        ("\\windows\\a.png", "is absolute"),
        ("C:\\a.png", "is absolute"),
        ("C:/a.png", "is absolute"),
        ("runs:x/a.png", "is absolute"),
        ("runs\\r1a\\a.png", "backslash"),
        ("runs/r1a\\a.png", "backslash"),
        ("a\0.png", "NUL"),
        ("..", "`..`"),
        ("../secret.png", "`..`"),
        ("runs/../secret.png", "`..`"),
        ("runs/r1a/../../../x.png", "`..`"),
        ("./secret.png", "`..`"),
        ("runs/./a.png", "`..`"),
        ("runs//a.png", "`..`"),
        ("runs/a.png/", "`..`"),
    ];
    for (path, why) in cases {
        let error = f.error("evidence", json!({ "path": path }));
        assert!(error.contains("The evidence path"), "{path:?}: {error}");
        assert!(error.contains(why), "{path:?}: {error}");
    }
}

#[test]
fn the_arguments_are_checked() {
    let mut f = fixture();
    assert!(!f.error("evidence", json!({})).is_empty());
    assert!(!f.error("evidence", json!({ "path": 5 })).is_empty());
    assert!(!f.error("evidence", json!({ "path": null })).is_empty());
    let why = f.error("evidence", json!({ "path": "a.png", "extra": 1 }));
    assert!(why.contains("unknown argument"), "{why}");
}
