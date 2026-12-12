//! The store page keys of `plugin.json`: what passes, and hostile values, each dropped with a
//! warning while the manifest still loads (wiki: Plugin manifest, Store page).

use super::manifest::{Manifest, ManifestError, parse};
use super::store_page::{
    ImageKind, MAX_ABOUT, MAX_CAPTION, MAX_KEYWORD, MAX_PUBLISHER_NAME, MAX_RELEASE_NOTES,
    check_https_url, check_license, markdown_images,
};
use serde_json::{Value, json};

fn base() -> Value {
    json!({ "id": "wiki", "name": "Wiki", "version": "1.0.0", "api": 1 })
}

fn full() -> Value {
    let mut v = base();
    let store = json!({
        "logo": "logo.svg",
        "publisher": { "name": "Papote", "url": "https://papote.dev" },
        "about": "Write and link pages.\n\n![The page list](screenshots/pages.png)\n\n- one\n- two",
        "screenshots": [{ "path": "screenshots/pages.png", "caption": "The page list" }],
        "keywords": ["docs", "markdown", "notes"],
        "homepage": "https://papote.dev/plugins/wiki",
        "repository": "https://github.com/papote/wiki",
        "support": "https://papote.dev/support?topic=wiki#form",
        "license": "MIT",
        "releaseNotes": "First release."
    });
    for (k, val) in store.as_object().into_iter().flatten() {
        v[k] = val.clone();
    }
    v
}

/// Parses `full()` after `edit`; the manifest must load.
fn loads(edit: impl FnOnce(&mut Value)) -> Manifest {
    let mut v = full();
    edit(&mut v);
    match parse(&v.to_string()) {
        Ok(m) => m,
        Err(e) => panic!("refused: {e}"),
    }
}

/// The manifest loads with exactly one warning, which names `field`.
fn dropped(field: &str, edit: impl FnOnce(&mut Value)) -> Manifest {
    let m = loads(edit);
    assert_eq!(m.warnings.len(), 1, "{:?}", m.warnings);
    assert!(
        m.warnings[0].starts_with(field),
        "{field}: {:?}",
        m.warnings
    );
    m
}

#[test]
fn every_store_key_is_read() {
    let m = loads(|_| {});
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let s = &m.store;
    assert_eq!(
        s.publisher.as_ref().map(|p| p.name.as_str()),
        Some("Papote")
    );
    assert_eq!(s.about_images, ["screenshots/pages.png"]);
    assert_eq!(s.screenshots[0].caption, "The page list");
    assert_eq!(s.keywords, ["docs", "markdown", "notes"]);
    assert_eq!(s.license.as_deref(), Some("MIT"));
    assert_eq!(s.release_notes.as_deref(), Some("First release."));
    assert_eq!(m.logo.as_deref(), Some("logo.svg"));
    assert_eq!(
        m.images().into_iter().collect::<Vec<_>>(),
        ["logo.svg", "screenshots/pages.png"]
    );
    assert_eq!(m.image_kind("logo.svg"), Some(ImageKind::Svg));
    assert_eq!(m.image_kind("plugin.json"), None);
}

#[test]
fn a_manifest_without_store_keys_stays_valid() {
    let m = parse(&base().to_string()).unwrap();
    assert!(m.warnings.is_empty());
    assert_eq!(m.store, Default::default());
}

#[test]
fn unknown_keys_are_still_refused_and_the_catalogue_cannot_be_claimed() {
    for key in [
        "signature",
        "origin",
        "badge",
        "rating",
        "installs",
        "source",
        "Publisher",
    ] {
        let r = parse(
            &{
                let mut v = full();
                v[key] = json!("official");
                v
            }
            .to_string(),
        );
        assert!(matches!(r, Err(ManifestError::Syntax(_))), "{key}: {r:?}");
    }
    let m = dropped("publisher", |v| v["publisher"]["verified"] = json!(true));
    assert_eq!(m.store.publisher, None);
}

#[test]
fn escaping_and_absolute_paths_are_dropped() {
    for bad in [
        "../secret.png",
        "screenshots/../../x.png",
        "/etc/x.png",
        "C:\\Windows\\x.png",
        "C:/Windows/x.png",
        "\\\\server\\share\\x.png",
        "//server/share/x.png",
        "file:///c:/x.png",
        "https://evil.example/x.png",
        "shots\\x.png",
        "shots//x.png",
        "shots/x.png:stream",
        "shots/x\u{0}.png",
        "shots/x.gif",
        "shots/x.svg",
        "shots/x",
        "",
    ] {
        let m = dropped("screenshots[0]", |v| {
            v["screenshots"][0]["path"] = json!(bad);
            v["about"] = json!("No images.");
        });
        assert!(m.store.screenshots.is_empty(), "{bad:?}");
        let m = dropped("about", |v| {
            v["about"] = json!(format!("See ![x]({bad})"));
        });
        assert_eq!(m.store.about, None, "{bad:?}");
        assert!(m.store.about_images.is_empty());
    }
    let m = loads(|v| v["screenshots"][0]["path"] = json!("./screenshots/pages.png"));
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
}

#[test]
fn a_logo_of_the_wrong_kind_is_dropped_but_an_escaping_one_refuses() {
    let m = dropped("logo", |v| v["logo"] = json!("logo.gif"));
    assert_eq!(m.logo, None);
    let m = dropped("logo", |v| v["logo"] = json!("logo.jpg"));
    assert_eq!(m.logo, None);
    for bad in [
        "../logo.svg",
        "C:\\logo.svg",
        "\\\\server\\logo.svg",
        "/logo.svg",
    ] {
        let r = parse(
            &{
                let mut v = full();
                v["logo"] = json!(bad);
                v
            }
            .to_string(),
        );
        assert!(matches!(r, Err(ManifestError::Invalid(_))), "{bad}: {r:?}");
    }
}

#[test]
fn urls_must_be_https() {
    for bad in [
        "http://papote.dev",
        "HTTPS://papote.dev",
        "javascript:alert(1)",
        "file:///c:/x",
        "data:text/html,<script>",
        "ftp://papote.dev",
        "//papote.dev",
        "papote.dev",
        "https://",
        "https:///path",
        "https://user:pw@evil.example",
        "https://papote.dev@evil.example/",
        "https://pap ote.dev",
        "https://papote.dev/\u{7}",
        "https://papote.dev/a\\b",
        "https://pàpote.dev",
        "https://[::1]/",
        "https://.papote.dev",
        "https://papote..dev",
        "https://papote.dev:99999",
        "https://papote.dev:",
        " https://papote.dev",
    ] {
        assert!(check_https_url(bad).is_err(), "{bad:?}");
        let m = dropped("homepage", |v| v["homepage"] = json!(bad));
        assert_eq!(m.store.homepage, None);
    }
    for good in [
        "https://papote.dev",
        "https://papote.dev:8443/a/b?c=d#e",
        "https://xn--ppote-6qa.dev/",
    ] {
        assert!(check_https_url(good).is_ok(), "{good}");
    }
    assert!(check_https_url(&format!("https://papote.dev/{}", "a".repeat(2_100))).is_err());
    let m = dropped("publisher.url", |v| {
        v["publisher"]["url"] = json!("javascript:alert(1)");
    });
    let publisher = m.store.publisher.unwrap();
    assert_eq!((publisher.name.as_str(), publisher.url), ("Papote", None));
    dropped("repository", |v| {
        v["repository"] = json!("http://github.com/x")
    });
    dropped("support", |v| {
        v["support"] = json!("mailto:help@papote.dev")
    });
}

#[test]
fn over_long_strings_are_dropped() {
    let m = dropped("about", |v| v["about"] = json!("a".repeat(MAX_ABOUT + 1)));
    assert_eq!(m.store.about, None);
    loads(|v| v["about"] = json!("é".repeat(MAX_ABOUT))); // characters, not bytes
    dropped("releaseNotes", |v| {
        v["releaseNotes"] = json!("a".repeat(MAX_RELEASE_NOTES + 1));
    });
    dropped("publisher.name", |v| {
        v["publisher"]["name"] = json!("p".repeat(MAX_PUBLISHER_NAME + 1));
    });
    let m = dropped("keywords[1]", |v| {
        v["keywords"][1] = json!("k".repeat(MAX_KEYWORD + 1));
    });
    assert_eq!(m.store.keywords, ["docs", "notes"]);
    dropped("screenshots[0]", |v| {
        v["screenshots"][0]["caption"] = json!("c".repeat(MAX_CAPTION + 1));
    });
    dropped("license", |v| v["license"] = json!("M".repeat(200)));
}

#[test]
fn too_many_items_drop_the_whole_key() {
    let m = dropped("keywords", |v| {
        v["keywords"] = json!((0..11).map(|i| format!("k{i}")).collect::<Vec<_>>());
    });
    assert!(m.store.keywords.is_empty());
    let m = dropped("screenshots", |v| {
        let shot = json!({ "path": "s.png", "caption": "" });
        v["screenshots"] = json!(vec![shot; 9]);
    });
    assert!(m.store.screenshots.is_empty());
}

#[test]
fn wrong_types_are_dropped() {
    dropped("publisher", |v| v["publisher"] = json!("Papote"));
    dropped("publisher", |v| {
        v["publisher"] = json!({ "url": "https://papote.dev" })
    });
    dropped("publisher.name", |v| v["publisher"]["name"] = json!(42));
    dropped("about", |v| v["about"] = json!(["a"]));
    dropped("screenshots", |v| v["screenshots"] = json!("s.png"));
    dropped("screenshots[0]", |v| v["screenshots"][0] = json!("s.png"));
    dropped("screenshots[0]", |v| {
        v["screenshots"][0]["caption"] = json!(null);
    });
    dropped("screenshots[0]", |v| {
        v["screenshots"][0]["alt"] = json!("x")
    });
    dropped("keywords", |v| v["keywords"] = json!("docs"));
    dropped("keywords[0]", |v| v["keywords"][0] = json!(7));
    dropped("homepage", |v| {
        v["homepage"] = json!({ "url": "https://x.dev" })
    });
    dropped("license", |v| v["license"] = json!(1));
    dropped("releaseNotes", |v| v["releaseNotes"] = json!(true));
    // `null` is an absent key, no warning.
    let m = loads(|v| v["homepage"] = json!(null));
    assert!(m.warnings.is_empty());
}

#[test]
fn control_characters_are_dropped() {
    for bad in [
        "Pa\u{0}pote",
        "Pa\npote",
        "Pa\u{1b}[31mpote",
        "Pa\u{7f}",
        "Pa\u{202e}etop",
        "Pa\u{2066}x",
    ] {
        dropped("publisher.name", |v| v["publisher"]["name"] = json!(bad));
        dropped("keywords[0]", |v| v["keywords"][0] = json!(bad));
        dropped("screenshots[0]", |v| {
            v["screenshots"][0]["caption"] = json!(bad)
        });
    }
    dropped("about", |v| v["about"] = json!("a\u{0}b"));
    dropped("about", |v| v["about"] = json!("a\u{202e}b"));
    dropped("releaseNotes", |v| v["releaseNotes"] = json!("a\u{8}b"));
    // Markdown keeps its line breaks and tabs.
    let m = loads(|v| v["releaseNotes"] = json!("- a\r\n- b\n\tc"));
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    dropped("publisher.name", |v| v["publisher"]["name"] = json!("   "));
}

#[test]
fn duplicate_items_are_dropped_once() {
    let m = loads(|v| v["keywords"] = json!(["docs", "Docs", "notes"]));
    assert_eq!(m.store.keywords, ["docs", "notes"]);
    let m = dropped("screenshots[1]", |v| {
        let shot = v["screenshots"][0].clone();
        v["screenshots"] = json!([shot.clone(), shot]);
    });
    assert_eq!(m.store.screenshots.len(), 1);
}

#[test]
fn licenses() {
    for good in [
        "MIT",
        "Apache-2.0",
        "GPL-2.0+",
        "MIT OR Apache-2.0",
        "(MIT AND BSD-3-Clause) OR LicenseRef-own",
        "GPL-2.0 WITH Classpath-exception-2.0",
    ] {
        assert!(check_license(good).is_ok(), "{good}");
    }
    for bad in [
        "",
        "MIT OR",
        "OR MIT",
        "(MIT",
        "MIT)",
        "MIT; rm -rf",
        "<b>MIT</b>",
        "MIT AND AND BSD",
        "MIT AND",
    ] {
        assert!(check_license(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn images_of_markdown() {
    let md = "![a](one.png) text ![b](<two words.png>) ![c](one.png \"title\") ![d][ref] ![e](\n";
    assert_eq!(markdown_images(md), ["one.png", "two words.png", ""]);
    assert!(markdown_images("no images, ![unclosed").is_empty());
}

#[test]
fn requires_with_an_unreadable_range_loads_with_a_warning() {
    let m = dropped("requires.git", |v| {
        v["requires"] = json!({ "git": "latest" })
    });
    assert_eq!(m.requires["git"], "latest");
    let r = parse(
        &{
            let mut v = full();
            v["requires"] = json!({ "Git": ">=1.0.0" });
            v
        }
        .to_string(),
    );
    assert!(matches!(r, Err(ManifestError::Invalid(_))), "{r:?}");
}

#[test]
fn image_kinds_check_the_first_bytes() {
    assert!(ImageKind::Png.matches(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"));
    assert!(!ImageKind::Png.matches(b"<svg onload=alert(1)>"));
    assert!(ImageKind::Jpeg.matches(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]));
    assert!(ImageKind::Webp.matches(b"RIFF\x10\0\0\0WEBPVP8 "));
    assert!(!ImageKind::Webp.matches(b"RIFF\x10\0\0\0WAVEfmt "));
    assert!(ImageKind::Svg.matches(b"\xEF\xBB\xBF\n  <svg xmlns='http://www.w3.org/2000/svg'/>"));
    assert!(!ImageKind::Svg.matches(b"\x89PNG"));
    assert_eq!(ImageKind::of("A/B.JPEG"), Some(ImageKind::Jpeg));
    assert_eq!(ImageKind::Svg.mime(), "image/svg+xml");
}
