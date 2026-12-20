//! `file.pdf` and the PDF fields of `file.info`: slices read alone, the end of the file, the cap,
//! the type from the first bytes, and what a hostile file, path or params get.

use super::Ws;
use crate::image::base64;
use crate::pdf::{MAX_PDF_BYTES, PDF_CHUNK_BYTES, is_pdf, version};
use serde_json::{Value, json};

/// A small PDF's bytes: its header and a body of `body` bytes counting up.
fn pdf(body: usize) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    b.extend((0..body).map(|i| (i % 251) as u8));
    b
}

/// A handler's whole error: `{ code, message, data? }`.
fn error_of(ws: &mut Ws, params: Value) -> Value {
    let msg = json!({ "jsonrpc": "2.0", "id": 4, "method": "file.pdf", "params": params });
    let answer: Value = serde_json::from_str(&ws.send(&msg).unwrap()).unwrap();
    answer.get("error").cloned().unwrap_or_else(|| panic!("{params}: no error in {answer}"))
}

fn slice(ws: &mut Ws, path: &str, offset: u64, length: u64) -> Value {
    ws.handler("file.pdf", json!({ "path": path, "offset": offset, "length": length })).unwrap()
}

#[test]
fn a_pdf_is_its_first_bytes() {
    assert!(is_pdf(b"%PDF-1.4\n"));
    assert!(is_pdf(b"%PDF-"));
    for not in [&b""[..], b"%PDF", b"%PDF1.7", b" %PDF-1.7", b"%pdf-1.7", b"\x89PNG"] {
        assert!(!is_pdf(not), "{not:?}");
    }
}

#[test]
fn slices_give_the_bytes_asked_and_the_whole_size() {
    let bytes = pdf(1000);
    let size = bytes.len();
    let mut ws = Ws::new("pdf-slices", &[("docs/a.pdf", &bytes)]);
    assert_eq!(slice(&mut ws, "docs/a.pdf", 0, 10), json!({ "data": base64(&bytes[..10]), "size": size }));
    assert_eq!(slice(&mut ws, "docs/a.pdf", 10, 100)["data"], base64(&bytes[10..110]));
    // Read slice after slice as the shell does, the document comes back whole, the size the same.
    let mut offset = 0;
    while offset < size {
        let s = slice(&mut ws, "docs/a.pdf", offset as u64, 300);
        assert_eq!(s["size"], size);
        let end = (offset + 300).min(size);
        assert_eq!(s["data"], base64(&bytes[offset..end]), "at {offset}");
        offset = end;
    }
}

#[test]
fn the_end_answers_what_is_left_then_nothing() {
    let bytes = pdf(100);
    let size = bytes.len() as u64;
    let mut ws = Ws::new("pdf-end", &[("a.pdf", &bytes)]);
    // Asked past the end: the bytes up to it, never more.
    assert_eq!(slice(&mut ws, "a.pdf", size - 3, 1000)["data"], base64(&bytes[bytes.len() - 3..]));
    assert_eq!(slice(&mut ws, "a.pdf", size, 10), json!({ "data": "", "size": size }));
    // Past the end (a file that shrank under the shell's reading): nothing, and the size now.
    assert_eq!(slice(&mut ws, "a.pdf", size + 50, 10), json!({ "data": "", "size": size }));
    // A whole slice of the most bytes asked at once.
    let big = pdf(PDF_CHUNK_BYTES as usize + 7);
    let mut ws = Ws::new("pdf-chunk", &[("big.pdf", &big)]);
    let s = slice(&mut ws, "big.pdf", 0, PDF_CHUNK_BYTES);
    assert_eq!(s["data"].as_str().unwrap().len() as u64, PDF_CHUNK_BYTES.div_ceil(3) * 4);
    assert_eq!(s["size"], big.len());
}

#[test]
fn a_file_over_the_cap_is_refused_from_its_size() {
    let mut ws = Ws::new("pdf-big", &[("big.pdf", b"%PDF-1.7\n")]);
    // Made sparse-sized without writing 64 MiB of content: only its length matters.
    let f = std::fs::OpenOptions::new().write(true).open(ws.path("big.pdf")).unwrap();
    f.set_len(MAX_PDF_BYTES + 1).unwrap();
    drop(f);
    let e = error_of(&mut ws, json!({ "path": "big.pdf", "offset": 0, "length": 10 }));
    assert_eq!(e["data"]["reason"], "too-large", "{e}");
    assert!(e["message"].as_str().unwrap().contains("64 MB"), "{e}");
    let info = ws.handler("file.info", json!({ "path": "big.pdf" })).unwrap();
    assert_eq!(info["pdf"], true);
    assert!(info.get("version").is_none(), "no whole read for a file not shown: {info}");
}

#[test]
fn the_version_reads_no_more_than_the_cap() {
    let bytes = pdf(64);
    let len = bytes.len() as u64;
    let ws = Ws::new("pdf-version-cap", &[("a.pdf", &bytes)]);
    let path = ws.path("a.pdf");
    let whole = crate::workspace::version_of(&bytes);
    assert_eq!(version(&path, len).unwrap(), Some(whole.clone()));
    assert_eq!(version(&path, len + 1).unwrap(), Some(whole));
    // Over the cap by its size, or (a file grown under the read) by what is read: no version.
    assert_eq!(version(&path, len - 1).unwrap(), None);
    assert!(version(&ws.path("nope.pdf"), len).is_err());
}

#[test]
fn info_says_a_pdf_with_its_version_whatever_its_name() {
    let bytes = pdf(64);
    let mut ws = Ws::new("pdf-info", &[("a.pdf", &bytes), ("named.txt", &bytes), ("fake.pdf", b"just text\n")]);
    let version = ws.handler("editor.version", json!({ "path": "a.pdf" })).unwrap()["version"].clone();
    let info = ws.handler("file.info", json!({ "path": "a.pdf" })).unwrap();
    assert_eq!((&info["pdf"], &info["version"], &info["size"]), (&json!(true), &version, &json!(bytes.len())));
    assert!(info.get("image").is_none(), "{info}");
    assert_eq!(ws.handler("file.info", json!({ "path": "named.txt" })).unwrap()["pdf"], true);
    assert_eq!(slice(&mut ws, "named.txt", 0, 5)["data"], base64(b"%PDF-"));
    let fake = ws.handler("file.info", json!({ "path": "fake.pdf" })).unwrap();
    assert!(fake.get("pdf").is_none() && fake.get("version").is_none(), "{fake}");
}

#[test]
fn what_is_not_a_pdf_is_refused() {
    let mut ws = Ws::new(
        "pdf-not",
        &[("fake.pdf", b"just text\n"), ("empty.pdf", b""), ("short.pdf", b"%PDF"), ("dir/a.pdf", &pdf(1))],
    );
    for path in ["fake.pdf", "empty.pdf", "short.pdf", "dir"] {
        let e = error_of(&mut ws, json!({ "path": path, "offset": 0, "length": 10 }));
        assert_eq!(e["data"]["reason"], "not-pdf", "{path}: {e}");
    }
    let missing = ws.handler("file.pdf", json!({ "path": "nope.pdf", "offset": 0, "length": 1 }));
    assert!(missing.unwrap_err().contains("not found"));
    for path in ["../a.pdf", "/etc/passwd", "C:/Windows/win.ini", "~/a.pdf", "dir/../../a.pdf"] {
        let err = ws.handler("file.pdf", json!({ "path": path, "offset": 0, "length": 1 })).unwrap_err();
        assert!(err.contains("outside"), "{path}: {err}");
    }
}

#[test]
fn bad_params_are_refused_as_such() {
    let mut ws = Ws::new("pdf-params", &[("a.pdf", &pdf(10))]);
    let bad = [
        json!({ "path": "a.pdf", "offset": 0 }),
        json!({ "path": "a.pdf", "length": 1 }),
        json!({ "offset": 0, "length": 1 }),
        json!({ "path": 3, "offset": 0, "length": 1 }),
        json!({ "path": "a.pdf", "offset": -1, "length": 1 }),
        json!({ "path": "a.pdf", "offset": 1.5, "length": 1 }),
        json!({ "path": "a.pdf", "offset": "0", "length": 1 }),
        json!({ "path": "a.pdf", "offset": MAX_PDF_BYTES + 1, "length": 1 }),
        json!({ "path": "a.pdf", "offset": 0, "length": 0 }),
        json!({ "path": "a.pdf", "offset": 0, "length": PDF_CHUNK_BYTES + 1 }),
        json!({ "path": "a.pdf", "offset": 0, "length": 1, "more": 1 }),
    ];
    for params in bad {
        assert_eq!(error_of(&mut ws, params.clone())["code"], -32602, "{params}");
    }
}

#[test]
fn a_worktree_root_reads_its_own_pdf() {
    let main = pdf(5);
    let other = pdf(9);
    let mut ws = Ws::new(
        "pdf-worktree",
        &[
            ("a.pdf", &main),
            (".papote/work/fix-x/.git", b"gitdir: ../../../.git/worktrees/fix-x\n"),
            (".papote/work/fix-x/a.pdf", &other),
        ],
    );
    let at = ws
        .handler("file.pdf", json!({ "path": "a.pdf", "offset": 0, "length": 100, "folder": "fix-x" }))
        .unwrap();
    assert_eq!(at, json!({ "data": base64(&other), "size": other.len() }));
    assert_eq!(slice(&mut ws, "a.pdf", 0, 100)["data"], base64(&main));
    let gone = ws.handler("file.pdf", json!({ "path": "a.pdf", "offset": 0, "length": 1, "folder": "gone" }));
    assert!(gone.unwrap_err().starts_with("worktree-gone"));
}

#[test]
fn the_agent_read_of_a_pdf_still_gives_no_bytes() {
    let bytes = pdf(32);
    let mut ws = Ws::new("pdf-read", &[("a.pdf", &bytes)]);
    let (text, err) = ws.call("read", json!({ "path": "a.pdf" }));
    assert!(!err, "{text}");
    assert!(!text.contains(&base64(&bytes)) && !text.contains("\"data\""), "{text}");
}
