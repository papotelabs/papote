//! Hostile input: page names, folders, ids and links built to leave the pages' folder, to name a
//! Windows device, to reach a prototype, or to make a search or a relink slow; an index that is
//! not what the plugin wrote; huge and deeply nested Markdown; and messages that are not what the
//! protocol says.

use std::time::Instant;

use serde_json::json;

use super::{Fixture, details};
use crate::doc::relink;
use crate::layout::{Layout, file_name_for, title_of};
use crate::links::{encoded, percent_decoded, resolve};
use crate::search::{MAX_HITS, search};

/// Runs `f` and fails when it took over `seconds`: the check for super-linear work.
fn within<T>(seconds: u64, f: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = f();
    assert!(started.elapsed().as_secs() < seconds, "took {:?}", started.elapsed());
    result
}

// ---- file names and page paths -------------------------------------------------------------

#[test]
fn a_name_never_becomes_a_windows_device_in_any_spelling() {
    for name in [
        "con",
        "CON",
        "Aux",
        "nul",
        "PRN",
        "com1",
        "COM9",
        "lpt1",
        "LPT9",
        "com¹",
        "COM²",
        "lpt³",
        "con.",
        "CON  ",
        "nul.txt",
        "ＣＯＮ",
    ] {
        let file = file_name_for(name);
        let stem = file.split('.').next().unwrap_or_default();
        assert!(!matches!(stem, "con" | "prn" | "aux" | "nul"), "{name:?} -> {file:?}");
        let device_number = (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.chars().count() == 4
            && stem.chars().last().is_some_and(|c| "123456789¹²³".contains(c));
        assert!(!device_number, "{name:?} -> {file:?}");
    }
}

#[test]
fn a_file_name_holds_only_letters_digits_and_single_dashes() {
    for name in [
        "../../etc/passwd",
        "a:b",
        "a\\b",
        "a\u{202e}b",
        "\0",
        "\n",
        "..",
        ".",
        "-",
        "---",
        "a  b",
        "__proto__",
        "constructor",
        "é\u{301}",
        "😀",
        &"é".repeat(100_000),
    ] {
        let file = file_name_for(name);
        assert!(!file.is_empty());
        assert!(file.chars().count() <= 60 + "-doc".len());
        assert!(file.chars().all(|c| c.is_alphanumeric() || c == '-'), "{name:?} -> {file:?}");
        assert!(!file.starts_with('-') && !file.ends_with('-') && !file.contains("--"), "{name:?} -> {file:?}");
    }
}

#[test]
fn a_page_path_that_a_file_system_would_read_as_something_else_is_refused() {
    let layout = Layout::new("/workspace", ".papote/wiki").unwrap();
    for refused in [
        "wiki/con.md",
        "wiki/CON.md",
        "wiki/aux.MD",
        "wiki/sub/nul.md",
        "wiki/com1.md",
        "wiki/lpt9.md",
        "wiki/com¹.md",
        "wiki/a.md:stream",
        "wiki/a:b.md",
        "wiki/a\0b.md",
        "wiki/a\nb.md",
        "wiki/.md",
        "wiki//../x.md",
        "wiki/a/../../x.md",
        "wiki\\..\\x.md",
        "  ",
        "",
        "wiki",
        "wiki/",
        "\\\\server\\share\\wiki\\x.md",
    ] {
        assert!(layout.page_path(refused).is_err(), "{refused:?} was accepted: {:?}", layout.page_path(refused));
    }
    for fine in [
        "wiki/a.md",
        "wiki/My notes (draft).md",
        "wiki/日本語/ü.md",
        "wiki/a.b.md",
        "wiki/constructor.md",
        "wiki/__proto__.md",
        "wiki/console.md",
    ] {
        assert!(layout.page_path(fine).is_ok(), "{fine:?}");
    }
}

#[test]
fn a_title_is_read_from_any_text_and_any_page_name() {
    for text in [
        "",
        "\u{feff}",
        "# ",
        "#",
        "\u{feff}# Title",
        "# \u{202e}x",
        &"# ".repeat(100_000),
        &"\n".repeat(1_000_000),
        "# é\n",
    ] {
        let _ = title_of(text, "wiki/é.md");
    }
    assert_eq!(title_of("", "wiki/a/é.md"), "é");
    assert_eq!(title_of("", "wiki/.md"), "");
    assert_eq!(title_of("", "wiki/x.MD"), "x");
}

// ---- links ---------------------------------------------------------------------------------

#[test]
fn percent_decoding_and_encoding_are_linear_and_total() {
    within(5, || {
        for text in [
            "%".repeat(1_000_000),
            "%zz".repeat(300_000),
            "%ff%fe".repeat(200_000),
            "%41".repeat(300_000),
            "é%".repeat(200_000),
        ] {
            let _ = percent_decoded(&text);
            let _ = encoded(&text);
        }
    });
    assert_eq!(percent_decoded("%41%"), "A%");
    assert_eq!(percent_decoded("%ff"), "%ff");
}

#[test]
fn a_link_resolves_to_a_page_only_by_its_id_or_its_name_never_by_a_prototype_property() {
    let mut fixture = Fixture::new();
    let page = fixture.store.create(details("Real page", "")).unwrap();
    let mut links = vec![json!("wiki:Real page"), json!(format!("wiki:{}", page.doc.id().as_str()))];
    for hostile in [
        "__proto__",
        "constructor",
        "toString",
        "hasOwnProperty",
        "",
        " ",
        "#",
        "#x",
        "%",
        "%00",
        "../x",
        "a/b",
        &"x".repeat(1_000_000),
        &"#".repeat(1_000_000),
        "\u{202e}",
        "Real page#", /* heading */
    ] {
        links.push(json!(format!("wiki:{hostile}")));
    }
    links.extend([
        json!(null),
        json!(5),
        json!([]),
        json!({}),
        json!("http://x"),
        json!("wiki"),
        json!("WIKI:Real page"),
    ]);
    let answer = within(10, || resolve(&mut fixture.store, &json!({ "workspace": "dev", "links": links })).unwrap());
    let results = answer["results"].as_array().unwrap();
    assert_eq!(results.len(), links.len());
    assert!(results[0]["route"].is_string() && results[1]["route"].is_string(), "{results:?}");
    for result in &results[2..results.len() - 7] {
        assert!(result["error"].is_string() || result["route"].is_string(), "{result}");
    }
    for result in &results[results.len() - 7..] {
        assert_eq!(result["error"], "invalid", "{result}");
    }
}

#[test]
fn resolving_with_malformed_params_is_not_a_panic() {
    let mut fixture = Fixture::new();
    for params in [
        json!(null),
        json!([]),
        json!("x"),
        json!({ "links": 5 }),
        json!({ "links": "wiki:x" }),
        json!({ "workspace": 5, "links": [] }),
        json!({ "links": [[]] }),
    ] {
        let _ = resolve(&mut fixture.store, &params);
    }
}

// ---- search and relink ---------------------------------------------------------------------

#[test]
fn a_search_of_a_huge_page_for_a_long_query_is_linear() {
    let mut fixture = Fixture::new();
    let mut doc = details("Big", "");
    doc.documentation = "a".repeat(90_000);
    fixture.store.create(doc).unwrap();
    let docs = fixture.store.list_texts().unwrap();
    let query = format!("{}b", "a".repeat(40_000));
    let results = within(5, || search(&docs, &query, MAX_HITS));
    assert_eq!(results.total, 0);
    let found = within(5, || search(&docs, &"a".repeat(40_000), MAX_HITS));
    assert_eq!(found.total, 1);
}

#[test]
fn a_search_for_hostile_text_finds_or_misses_without_panicking() {
    let mut fixture = Fixture::new();
    for name in ["İstanbul", "ǅ", "ß", "ΑΣ", "😀", "a\u{301}"] {
        fixture.store.create(details(name, "İ ß ǅ Σ")).unwrap();
    }
    let docs = fixture.store.list_texts().unwrap();
    for query in [
        "i",
        "İ",
        "ß",
        "SS",
        "σ",
        "ς",
        "😀",
        "\u{301}",
        "ǆ",
        "\0",
        "\u{202e}",
        "%",
        "[",
        "(",
        "\\",
        &"İ".repeat(10_000),
    ] {
        let results = search(&docs, query, MAX_HITS);
        assert!(results.total <= docs.len());
        for hit in &results.hits {
            assert!(hit.excerpt.chars().count() < 400);
        }
    }
    assert_eq!(search(&docs, "   ", MAX_HITS).total, 0);
}

#[test]
fn a_search_of_a_thousand_pages_is_bounded() {
    let mut fixture = Fixture::new();
    for n in 0..300 {
        let mut doc = details(&format!("Page {n}"), "about things");
        doc.documentation = "lorem ipsum dolor sit amet ".repeat(400);
        fixture.store.create(doc).unwrap();
    }
    let docs = fixture.store.list_texts().unwrap();
    let results = within(10, || search(&docs, "amet lorem", MAX_HITS));
    assert_eq!(results.total, 300);
    assert_eq!(within(10, || search(&docs, "zzz", MAX_HITS)).total, 0);
}

#[test]
fn relinking_hostile_markdown_is_linear() {
    let hostile = [
        "[".repeat(200_000),
        "[[".repeat(100_000),
        "[[a".repeat(100_000),
        "[[a]".repeat(100_000),
        "`".repeat(200_000),
        "`a".repeat(100_000),
        "``a`".repeat(50_000),
        "[[x]]`".repeat(50_000),
        "~~~\n".repeat(50_000),
        "```\n[[x]]\n".repeat(30_000),
        " ".repeat(300_000) + "```",
        "[[x|".repeat(100_000),
        "[[x#".repeat(100_000),
        format!("{}x{}", "[[".repeat(50_000), "]]".repeat(50_000)),
        "> ".repeat(100_000) + "[[x]]",
        "- ".repeat(100_000) + "[[x]]",
    ];
    within(15, || {
        for text in &hostile {
            let _ = relink(text, "x", "y");
        }
    });
    assert_eq!(relink("a [[X]] b `[[x]]` [[x|label]]", "x", "z"), "a [[z]] b `[[x]]` [[z|label]]");
}
