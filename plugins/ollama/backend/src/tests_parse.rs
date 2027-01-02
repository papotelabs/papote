//! The parsing of what comes from outside: model names, registry.ollama.ai's manifests and
//! `ollama pull`'s output, broken input included.

use crate::names::{self, ModelRef};
use crate::pull_log::{Bar, PullLog, human_bytes};
use crate::registry;

#[test]
fn a_name_is_checked_before_any_url_is_built_from_it() {
    let m = ModelRef::parse(" qwen3:8b ").unwrap();
    assert_eq!(
        (m.full(), m.manifest_url(), m.page_url()),
        (
            "qwen3:8b".into(),
            "https://registry.ollama.ai/v2/library/qwen3/manifests/8b".into(),
            "https://ollama.com/library/qwen3".into()
        )
    );
    let m = ModelRef::parse("huihui_ai/qwen3-abliterated").unwrap();
    assert_eq!(m.full(), "huihui_ai/qwen3-abliterated:latest");
    assert_eq!(
        m.manifest_url(),
        "https://registry.ollama.ai/v2/huihui_ai/qwen3-abliterated/manifests/latest",
        "no library/ for a user's model"
    );
    assert_eq!(
        m.page_url(),
        "https://ollama.com/huihui_ai/qwen3-abliterated"
    );
    assert_eq!(
        ModelRef::parse("library/qwen3:4b").unwrap().full(),
        "qwen3:4b"
    );
    for bad in [
        "",
        "qwen3:",
        ":8b",
        "a/b/c",
        "../x",
        "x/..",
        "qw en",
        "qwen3:8b:x",
        "-rm",
        "x?y",
        "x#y",
        "x%2e",
        "hf.co/u/m",
        "a:b/c",
        "é",
        &"a".repeat(81),
    ] {
        assert!(ModelRef::parse(bad).is_err(), "{bad:?} was taken");
    }
}

#[test]
fn a_search_is_percent_encoded_whole() {
    assert_eq!(
        names::search_url(" qwen3 coder ").unwrap(),
        "https://ollama.com/search?q=qwen3%20coder"
    );
    assert_eq!(
        names::search_url("a&b=c/é").unwrap(),
        "https://ollama.com/search?q=a%26b%3Dc%2F%C3%A9"
    );
    assert!(names::search_url("  ").is_err());
    assert!(names::search_url(&"x".repeat(101)).is_err());
}

#[test]
fn a_local_name_is_never_an_option_for_ollama() {
    assert!(names::is_local_name("hf.co/user/repo:Q4_K_M"));
    for bad in ["", "-h", "a b", "a\"b", "a\nb"] {
        assert!(!names::is_local_name(bad), "{bad:?}");
    }
}

const MANIFEST: &str = r#"{"schemaVersion":2,"mediaType":"application/vnd.docker.distribution.manifest.v2+json",
"config":{"mediaType":"application/vnd.docker.container.image.v1+json","digest":"sha256:e18a783aae5525fd2852fc94c985541a77e791e034abc2d3056474d59de336fc","size":487},
"layers":[{"mediaType":"application/vnd.ollama.image.model","digest":"sha256:3e4cb14174460404e7a233e531675303b2fbf7749c02f91864fe311ab6344e4f","size":2497280480},
{"mediaType":"application/vnd.ollama.image.template","digest":"sha256:2d54db2b9bb29ce7db54fea63a891f5859603813c555b1f88b5e0994652897f9","size":1506},
{"mediaType":"application/vnd.ollama.image.license","digest":"sha256:d18a5cc71b84bc4af394a31116bd3932b42241de70c77d2b76d69a314ec8aa12","size":11338},
{"mediaType":"application/vnd.ollama.image.params","digest":"sha256:cff3f395ef3756ab63e58b0ad1b32bb6f802905cae1472e6a12034e4246fbbdb","size":120}]}"#;

#[test]
fn a_manifests_size_is_the_sum_of_its_blobs() {
    let m = registry::parse(MANIFEST.as_bytes()).unwrap();
    assert_eq!(m.layers.len(), 5, "the config too");
    assert_eq!(m.total(), 2_497_280_480 + 1506 + 11338 + 120 + 487);
    assert_eq!(m.layers[0].short(), "3e4cb1417446");
}

#[test]
fn a_broken_manifest_is_refused_whole() {
    let one = |digest: &str, size: &str| {
        format!(r#"{{"layers":[{{"digest":"{digest}","size":{size}}}]}}"#)
    };
    let good = "sha256:3e4cb14174460404e7a233e531675303b2fbf7749c02f91864fe311ab6344e4f";
    assert_eq!(
        registry::parse(one(good, "10").as_bytes()).unwrap().total(),
        10
    );
    for bad in [
        one("sha256:short", "10"),
        one(&good.to_uppercase().replace("SHA256", "sha256"), "10"),
        one(good, "-1"),
        one(good, "\"10\""),
        r#"{"layers":[]}"#.into(),
        "<html>".into(),
        "{}".into(),
        format!(r#"{{"layers":[{{"digest":"{good}","size":1}}],"config":{{"digest":"x"}}}}"#),
    ] {
        assert!(registry::parse(bad.as_bytes()).is_err(), "{bad}");
    }
}

/// As `ollama pull` redraws its lines: escapes, carriage returns, a spinner.
const PULLING: &str = "\u{1b}[?25l\u{1b}[?2026hpulling manifest \u{280b}\u{1b}[K\n\u{1b}[?2026l\u{1b}[?2026h\u{1b}[A\u{1b}[1Gpulling manifest \u{1b}[K\npulling 3e4cb1417446:  41% \u{2595}\u{2588}\u{2588}\u{2588}\u{2588}       \u{258f} 1.0 GB/2.5 GB   38 MB/s   1m20s\u{1b}[K\n\u{1b}[?2026l";

#[test]
fn reads_the_bars_of_ollama_pull() {
    let mut log = PullLog::default();
    log.feed(PULLING);
    assert_eq!(log.status.as_deref(), Some("pulling manifest"));
    assert_eq!(
        log.bars["3e4cb1417446"],
        Bar {
            percent: 41,
            size: Some(2_500_000_000)
        }
    );
    // Redrawn further on; a layer done reads its size alone.
    log.feed("\rpulling 3e4cb1417446: 100% \u{2595}\u{2588}\u{2588}\u{258f} 2.5 GB\u{1b}[K\npulling 2d54db2b9bb2: 100% \u{2595}\u{2588}\u{258f} 1.5 KB\nverifying sha256 digest \u{280b}\nwriting manifest\nsuccess \u{1b}[K\n");
    assert_eq!(log.bars["3e4cb1417446"].percent, 100);
    assert_eq!(log.bars["2d54db2b9bb2"].size, Some(1500));
    assert!(log.succeeded());
    assert_eq!(log.error, None);
}

#[test]
fn reads_the_error_ollama_pull_ends_with() {
    let mut log = PullLog::default();
    log.feed("pulling manifest \u{1b}[K\nError: pull model manifest: file does not exist\n");
    assert_eq!(
        log.error.as_deref(),
        Some("pull model manifest: file does not exist")
    );
    assert!(!log.succeeded());
}

#[test]
fn output_it_cannot_read_is_left_out() {
    let mut log = PullLog::default();
    for junk in [
        "pulling 3e4cb141744: 41%",
        "pulling zzzzzzzzzzzz: 5%",
        "pulling 3e4cb1417446: 250% x",
        "pulling 3e4cb1417446: no percent",
        "Error:",
        "\u{1b}[",
        "random words",
        "pulling 3e4c\u{e9}",
    ] {
        log.feed(junk);
        log.feed("\n");
    }
    assert!(log.bars.is_empty(), "{:?}", log.bars);
    assert_eq!((log.status.clone(), log.error.clone()), (None, None));
    // A line cut at a read's edge: a percent without its size.
    log.feed("pulling 3e4cb1417446:  7% \u{2595}");
    assert_eq!(
        log.bars["3e4cb1417446"],
        Bar {
            percent: 7,
            size: None
        }
    );
    assert_eq!(
        (
            human_bytes("2.5", "GB"),
            human_bytes("x", "GB"),
            human_bytes("1", "PB"),
            human_bytes("-1", "B")
        ),
        (Some(2_500_000_000), None, None, None)
    );
}

#[test]
fn a_long_error_is_cut_and_cleaned() {
    let mut log = PullLog::default();
    log.feed(&format!("Error: \u{202E}{}\n", "x".repeat(1000)));
    let error = log.error.unwrap();
    assert!(!error.contains('\u{202E}'));
    assert_eq!(error.chars().count(), 301);
}
