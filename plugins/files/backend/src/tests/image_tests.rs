//! `file.image` and the image fields of `file.info`: the type from the first bytes, the pixel size
//! from the header, the cap, and what a hostile file or path gets.

use super::Ws;
use crate::image::{MAX_IMAGE_BYTES, base64, dimensions, is_svg, mime_of};
use serde_json::{Value, json};

/// A PNG's first bytes: the signature and an IHDR of `w` × `h`.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(b"\x08\x06\0\0\0rest");
    b
}

fn gif(w: u16, h: u16) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&h.to_le_bytes());
    b.extend_from_slice(b"\0\0\0;");
    b
}

/// A JPEG with an APP0 segment, then a SOF0 frame header of `w` × `h`.
fn jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = b"\xff\xd8\xff\xe0\x00\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0".to_vec();
    b.extend_from_slice(b"\xff\xff\xc0\x00\x11\x08");
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, 0xff, 0xd9]);
    b
}

fn webp(chunk: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
    b.extend_from_slice(chunk);
    b.extend_from_slice(&[0, 0, 0, 0]);
    b.extend_from_slice(body);
    b
}

/// A handler's whole error: `{ code, message, data? }`.
fn error_of(ws: &mut Ws, method: &str, params: Value) -> Value {
    let msg = json!({ "jsonrpc": "2.0", "id": 4, "method": method, "params": params });
    let answer: Value = serde_json::from_str(&ws.send(&msg).unwrap()).unwrap();
    answer
        .get("error")
        .cloned()
        .unwrap_or_else(|| panic!("{method} {params}: no error in {answer}"))
}

#[test]
fn base64_is_standard_and_padded() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
}

#[test]
fn the_type_comes_from_the_first_bytes() {
    assert_eq!(mime_of(&png(1, 1)), Some("image/png"));
    assert_eq!(mime_of(&jpeg(1, 1)), Some("image/jpeg"));
    assert_eq!(mime_of(&gif(1, 1)), Some("image/gif"));
    assert_eq!(mime_of(&webp(b"VP8X", &[0; 10])), Some("image/webp"));
    assert_eq!(mime_of(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), Some("image/svg+xml"));
    for not in [&b""[..], b"GIF8", b"GIF90a", b"RIFF\0\0\0\0WAVE", b"%PDF-1.7", b"hello", b"\x89PN"] {
        assert_eq!(mime_of(not), None, "{not:?}");
    }
}

#[test]
fn an_svg_is_its_root_tag_after_what_may_come_first() {
    let yes: [&[u8]; 6] = [
        b"<svg>",
        b"\xef\xbb\xbf  <svg\n width='1'>",
        b"<?xml version=\"1.0\"?>\n<!-- made by hand -->\n<svg/>",
        b"<?xml version='1.0'?><?xml-stylesheet href='a.css'?><svg>",
        b"<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n<svg>",
        b"<!-- a -->   <!-- b --><svg\t>",
    ];
    for s in yes {
        assert!(is_svg(s), "{}", String::from_utf8_lossy(s));
    }
    let no: [&[u8]; 9] = [
        b"",
        b"<svgs>",
        b"<html><svg>",
        b"text <svg>",
        b"<!-- never closed <svg>",
        b"<?xml never closed <svg>",
        b"<!DOCTYPE svg [<!ENTITY a \"aaaa\">]><svg>&a;</svg>",
        b"<!DOCTYPE svg",
        b"<SVG>",
    ];
    for s in no {
        assert!(!is_svg(s), "{}", String::from_utf8_lossy(s));
    }
}

#[test]
fn the_size_comes_from_each_header() {
    assert_eq!(dimensions(&png(1440, 900), "image/png"), Some((1440, 900)));
    assert_eq!(dimensions(&gif(320, 200), "image/gif"), Some((320, 200)));
    assert_eq!(dimensions(&jpeg(1440, 900), "image/jpeg"), Some((1440, 900)));
    // Lossy: frame tag, start code, 14-bit width and height (the top bits are the scale).
    let lossy = webp(b"VP8 ", &[0, 0, 0, 0x9d, 0x01, 0x2a, 0x40, 0xc1, 0x20, 0x03]);
    assert_eq!(dimensions(&lossy, "image/webp"), Some((320, 800)));
    // Lossless: 0x2f, then width-1 and height-1 in 14 bits each.
    let bits: u32 = 319 | (199 << 14);
    let mut body = vec![0x2f];
    body.extend_from_slice(&bits.to_le_bytes());
    assert_eq!(dimensions(&webp(b"VP8L", &body), "image/webp"), Some((320, 200)));
    // Extended: flags, then width-1 and height-1 in 24 bits each.
    let ext = webp(b"VP8X", &[0, 0, 0, 0, 0x3f, 0x01, 0, 0xc7, 0, 0]);
    assert_eq!(dimensions(&ext, "image/webp"), Some((320, 200)));
    assert_eq!(dimensions(b"<svg width='10' height='10'/>", "image/svg+xml"), None);
}

#[test]
fn a_truncated_or_lying_header_gives_no_size_and_no_panic() {
    let p = png(1440, 900);
    let j = jpeg(1440, 900);
    for cut in 0..p.len() {
        let _ = dimensions(&p[..cut], "image/png");
    }
    for cut in 0..j.len() {
        let _ = dimensions(&j[..cut], "image/jpeg");
    }
    assert_eq!(dimensions(&p[..20], "image/png"), None);
    assert_eq!(dimensions(&j[..j.len() - 16], "image/jpeg"), None);
    assert_eq!(dimensions(b"GIF89a\x01", "image/gif"), None);
    assert_eq!(dimensions(b"RIFF\0\0\0\0WEBPVP8 ", "image/webp"), None);
    // Sizes past the format's limits, or zero, are not trusted.
    assert_eq!(dimensions(&png(u32::MAX, 10), "image/png"), None);
    assert_eq!(dimensions(&png(0, 10), "image/png"), None);
    assert_eq!(dimensions(&gif(0, 0), "image/gif"), None);
    assert_eq!(dimensions(&jpeg(10, 0), "image/jpeg"), None);
    // A PNG whose first chunk is not IHDR.
    let mut wrong = png(10, 10);
    wrong[12..16].copy_from_slice(b"tEXt");
    assert_eq!(dimensions(&wrong, "image/png"), None);
    // A JPEG segment whose length runs past the end, is under 2, or reaches the scan first.
    assert_eq!(dimensions(b"\xff\xd8\xff\xe1\xff\xff", "image/jpeg"), None);
    assert_eq!(dimensions(b"\xff\xd8\xff\xe1\x00\x01\xff\xc0", "image/jpeg"), None);
    assert_eq!(dimensions(b"\xff\xd8\xff\xda\x00\x08", "image/jpeg"), None);
    assert_eq!(dimensions(b"\xff\xd8\xff\xd0\xff\xd1\xff\xd9", "image/jpeg"), None);
    assert_eq!(dimensions(b"\xff\xd8junk", "image/jpeg"), None);
    // DHT (0xc4) is no frame header, though in the SOF range.
    assert_eq!(dimensions(b"\xff\xd8\xff\xc4\x00\x02\xff\xd9", "image/jpeg"), None);
}

#[test]
fn image_answers_the_bytes_type_size_version_and_pixels() {
    let bytes = png(1440, 900);
    let mut ws = Ws::new("image-png", &[("shots/a.png", &bytes)]);
    let a = ws.handler("file.image", json!({ "path": "shots/a.png" })).unwrap();
    let version = ws.handler("editor.version", json!({ "path": "shots/a.png" })).unwrap()["version"].clone();
    assert_eq!(
        a,
        json!({
            "path": "shots/a.png", "mime": "image/png", "data": base64(&bytes), "size": bytes.len(),
            "version": version, "width": 1440, "height": 900,
        })
    );
    let info = ws.handler("file.info", json!({ "path": "shots/a.png" })).unwrap();
    assert_eq!(
        (&info["image"], &info["mime"], &info["version"], &info["type"]),
        (&json!(true), &json!("image/png"), &version, &json!("PNG image"))
    );
}

#[test]
fn an_svg_is_previewed_and_stays_text() {
    let svg = b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>\n";
    let mut ws = Ws::new("image-svg", &[("icon.svg", svg)]);
    let info = ws.handler("file.info", json!({ "path": "icon.svg" })).unwrap();
    assert_eq!(
        (&info["binary"], &info["image"], &info["mime"]),
        (&json!(false), &json!(true), &json!("image/svg+xml"))
    );
    let a = ws.handler("file.image", json!({ "path": "icon.svg" })).unwrap();
    assert_eq!(a["mime"], "image/svg+xml");
    assert_eq!(a["data"], base64(svg));
    assert!(a.get("width").is_none());
}

#[test]
fn the_name_says_nothing_the_bytes_decide() {
    let mut ws = Ws::new(
        "image-lie",
        &[("real.txt", &gif(4, 4)), ("fake.png", b"just text\n"), ("fake.svg", b"<html><svg/></html>")],
    );
    let real = ws.handler("file.image", json!({ "path": "real.txt" })).unwrap();
    assert_eq!((&real["mime"], &real["width"]), (&json!("image/gif"), &json!(4)));
    for path in ["fake.png", "fake.svg"] {
        let e = error_of(&mut ws, "file.image", json!({ "path": path }));
        assert_eq!(e["data"]["reason"], "not-image", "{path}");
        let info = ws.handler("file.info", json!({ "path": path })).unwrap();
        assert!(info.get("image").is_none() && info.get("mime").is_none(), "{path}: {info}");
    }
}

#[test]
fn a_file_over_the_cap_is_refused_before_it_is_read() {
    let mut big = png(10, 10);
    big.resize(MAX_IMAGE_BYTES as usize + 1, 0);
    let mut at_cap = png(10, 10);
    at_cap.resize(MAX_IMAGE_BYTES as usize, 0);
    let mut ws = Ws::new("image-big", &[("big.png", &big), ("cap.png", &at_cap)]);
    let e = error_of(&mut ws, "file.image", json!({ "path": "big.png" }));
    assert_eq!(e["data"]["reason"], "too-large");
    assert!(e["message"].as_str().unwrap().contains("2.5 MB"), "{e}");
    let info = ws.handler("file.info", json!({ "path": "big.png" })).unwrap();
    assert_eq!((&info["image"], &info["mime"]), (&json!(true), &json!("image/png")));
    assert!(info.get("version").is_none(), "no whole read for a file not previewed");
    let cap = ws.handler("file.image", json!({ "path": "cap.png" })).unwrap();
    assert_eq!(cap["size"], MAX_IMAGE_BYTES);
}

#[test]
fn hostile_paths_and_entries_are_refused() {
    let mut ws = Ws::new("image-paths", &[("dir/a.png", &png(1, 1)), ("empty.png", b"")]);
    for path in ["../a.png", "/etc/passwd", "C:/Windows/win.ini", "~/a.png", "dir/../../a.png"] {
        let err = ws.handler("file.image", json!({ "path": path })).unwrap_err();
        assert!(err.contains("outside"), "{path}: {err}");
    }
    assert!(ws.handler("file.image", json!({ "path": "nope.png" })).unwrap_err().contains("not found"));
    assert_eq!(error_of(&mut ws, "file.image", json!({ "path": "dir" }))["data"]["reason"], "not-image");
    assert_eq!(error_of(&mut ws, "file.image", json!({ "path": "empty.png" }))["data"]["reason"], "not-image");
    assert_eq!(error_of(&mut ws, "file.image", json!({ "path": 3 }))["code"], -32602);
    assert_eq!(error_of(&mut ws, "file.image", json!({ "path": "dir/a.png", "more": 1 }))["code"], -32602);
}

#[test]
fn a_link_is_read_as_what_it_points_to_inside_the_workspace() {
    // The sandbox keeps the component inside the workspace (wiki: Plugin sandbox): natively, the
    // test can only check that a link is followed as `read` and the editor follow it.
    let mut ws = Ws::new("image-link", &[("a.png", &png(2, 3))]);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(ws.path("a.png"), ws.path("l.png")).is_ok();
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(ws.path("a.png"), ws.path("l.png")).is_ok();
    if !made {
        eprintln!("no file link on this system (Windows without Developer Mode): skipped");
        return;
    }
    let l = ws.handler("file.image", json!({ "path": "l.png" })).unwrap();
    assert_eq!((&l["path"], &l["width"], &l["height"]), (&json!("l.png"), &json!(2), &json!(3)));
}

#[test]
fn the_agent_read_of_an_image_still_gives_no_bytes() {
    let bytes = png(16, 16);
    let mut ws = Ws::new("image-read", &[("a.png", &bytes)]);
    let (text, err) = ws.call("read", json!({ "path": "a.png" }));
    assert!(!err, "{text}");
    assert!(!text.contains(&base64(&bytes)), "{text}");
    assert!(!text.contains("\"data\""), "{text}");
}
