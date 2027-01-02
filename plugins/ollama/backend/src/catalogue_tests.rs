//! ollama.com's search page as it was on 2027-01-01 (cut down, the markup kept), a search with
//! no result, and pages this plugin must not misread.

use super::*;

const DOWNLOAD_ICON: &str = r#"<svg class="flex-none" width="15" height="15" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3.5v12"/></svg>"#;

/// One result of the page, as ollama.com writes it.
struct Result<'a> {
    href: &'a str,
    title: &'a str,
    updated: &'a str,
    caps: &'a [&'a str],
    description: Option<&'a str>,
    downloads: &'a str,
    short: &'a str,
    sizes: &'a [&'a str],
}

/// A result at `href` with little in it.
fn at(href: &str) -> Result<'_> {
    Result {
        href,
        title: "x",
        updated: "May 1, 2026",
        caps: &[],
        description: None,
        downloads: "1",
        short: "1",
        sizes: &[],
    }
}

impl Result<'_> {
    fn html(&self) -> String {
        let caps: String = self
            .caps
            .iter()
            .map(|c| format!(r#"<span  class="inline-flex rounded-md bg-indigo-50">{c}</span>"#))
            .collect();
        let sizes: String = self
            .sizes
            .iter()
            .map(|s| {
                format!("\n      <span  class=\"inline-flex rounded-md bg-[#ddf4ff]\">{s}</span>")
            })
            .collect();
        let description = self.description.map_or_else(String::new, |d| {
            format!(r#"<p class="mt-1 line-clamp-2 text-[15px]">{d}</p>"#)
        });
        let Result {
            href,
            title,
            updated,
            downloads,
            short,
            ..
        } = self;
        format!(
            r#"<li  class="border-t-[0.5px] border-line first:border-t-0">
  <a href="{href}" class="group grid grid-cols-1 gap-x-4 px-4 py-6">
    <div class="flex min-w-0 items-baseline gap-2.5">
      <h2 class="min-w-0 truncate text-xl font-medium" title="{title}">
        <span >{title}</span>
      </h2>
      <span class="flex-none text-[15px] tabular-nums text-muted" title="Updated {updated}">2w</span>
    </div>
    <div class="order-last mt-3 flex flex-wrap">{caps}
    </div>
    {description}
    <div class="mt-3 flex flex-wrap items-center gap-2 text-sm">
      <span class="inline-flex items-center gap-1.5 tabular-nums" title="{downloads} downloads">{DOWNLOAD_ICON}<span >{short}</span></span>
      <span class="inline-flex items-center gap-1.5 tabular-nums">{DOWNLOAD_ICON}<span >13 tags</span></span>{sizes}
    </div>
  </a>
</li>"#
        )
    }
}

fn page(count: usize, results: &[String]) -> String {
    format!(
        r#"<!doctype html><html><head><link rel="icon" href="/public/icon-16x16.png"></head><body>
<nav><a href="/search">Models</a><a href="/download">Download</a></nav>
<div hidden data-result-count="{count}" data-has-more="false"></div>
<ul role="list" class="overflow-hidden rounded-3xl">{}</ul>
<footer><a href="/blog">Blog</a></footer></body></html>"#,
        results.join("\n")
    )
}

const QWEN_TEXT: &str = "Qwen3 is the latest generation of large language models in Qwen series, offering a comprehensive suite of dense and mixture-of-experts (MoE) models.";

fn qwen() -> String {
    Result {
        title: "qwen3",
        updated: "October 10, 2025",
        caps: &["tools", "thinking"],
        description: Some(QWEN_TEXT),
        downloads: "50,268,654",
        short: "50.3M",
        sizes: &["0.6b", "1.7b", "4b", "8b", "14b", "30b", "32b", "235b"],
        ..at("/library/qwen3")
    }
    .html()
}

#[test]
fn reads_the_results_as_the_page_lists_them() {
    let coder = Result {
        title: "qwen3-coder",
        caps: &["tools"],
        description: Some(
            "Alibaba&#39;s performant long context models for agentic &amp; coding tasks.",
        ),
        sizes: &["30b", "480b"],
        ..at("/library/qwen3-coder")
    }
    .html();
    let community = Result {
        title: "jamescaden7136/dudz-math-code",
        downloads: "41",
        sizes: &["0.6b"],
        ..at("/jamescaden7136/dudz-math-code")
    }
    .html();
    let found = parse(page(3, &[qwen(), coder, community]).as_bytes()).unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(
        found[0],
        Entry {
            name: "qwen3".into(),
            community: false,
            description: Some(QWEN_TEXT.into()),
            sizes: ["0.6b", "1.7b", "4b", "8b", "14b", "30b", "32b", "235b"]
                .map(String::from)
                .to_vec(),
            capabilities: vec!["tools".into(), "thinking".into()],
            downloads: Some(50_268_654),
            updated: Some("2025-10-10".into()),
        }
    );
    assert_eq!(
        found[1].description.as_deref(),
        Some("Alibaba's performant long context models for agentic & coding tasks.")
    );
    assert_eq!(found[2].name, "jamescaden7136/dudz-math-code");
    assert!(found[2].community);
    assert_eq!(found[2].description, None);
    assert_eq!(found[2].sizes, ["0.6b"]);
    assert_eq!(found[2].to_json()["downloads"], 41);
}

#[test]
fn a_search_with_no_result_is_empty_not_unreadable() {
    let none = r#"<div hidden data-result-count="0" data-has-more="false"></div><ul role="list"><li class="px-6 py-16">No models found.</li></ul>"#;
    assert_eq!(parse(none.as_bytes()).unwrap(), []);
    assert_eq!(parse(b"<ul><li>No models found.</li></ul>").unwrap(), []);
}

#[test]
fn a_page_this_plugin_cannot_read_says_so() {
    for page in [
        "",
        "<html><body>Just a moment…</body></html>",
        "{\"error\":\"rate limited\"}",
        "<div data-result-count=\"20\"></div><ul></ul>",
    ] {
        let why = parse(page.as_bytes()).unwrap_err();
        assert!(why.contains("could not read"), "{page}: {why}");
    }
    assert!(
        parse(&[0xff, 0xfe, 0x00, 0x80]).is_err(),
        "bytes that are not text"
    );
}

#[test]
fn links_that_are_not_a_models_are_left_out() {
    let mut hostile: Vec<String> = [
        "/library/../admin",
        "/library/qwen3/extra",
        "/library/qw en",
        "//evil.example/x",
        "/library/-rm",
    ]
    .iter()
    .map(|href| at(href).html())
    .collect();
    hostile.extend([qwen(), qwen()]);
    let found = parse(page(7, &hostile).as_bytes()).unwrap();
    let names: Vec<&str> = found.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["qwen3"], "each model once, nothing else");
}

#[test]
fn what_a_result_holds_is_cleaned_and_bounded() {
    let spoof = format!("Evil \u{202E}txt.exe <b>bold</b> {}", "long ".repeat(200));
    let odd = Result {
        title: "odd",
        updated: "Smarch 40, 2026",
        caps: &["Not A Capability", "vision"],
        description: Some(&spoof),
        downloads: "many",
        sizes: &["8B", "9b", "9b", "2w", "latest"],
        ..at("/library/odd")
    }
    .html();
    let found = parse(page(1, &[odd]).as_bytes()).unwrap();
    let entry = &found[0];
    let description = entry.description.as_deref().unwrap();
    assert!(
        description.starts_with("Evil txt.exe bold long"),
        "{description}"
    );
    assert!(!description.contains('\u{202E}'));
    assert_eq!(description.chars().count(), 301, "cut, with its ellipsis");
    assert_eq!(entry.updated, None, "a date that is not one is left out");
    assert_eq!(entry.downloads, None);
    assert_eq!(entry.sizes, ["9b"], "lower case, once, a size's shape");
    assert_eq!(entry.capabilities, ["vision", "latest"]);
}

#[test]
fn a_huge_page_is_read_up_to_its_limits() {
    let many: Vec<String> = (0..80)
        .map(|i| {
            Result {
                sizes: &["1b"],
                ..at(&format!("/library/m{i}"))
            }
            .html()
        })
        .collect();
    assert_eq!(
        parse(page(80, &many).as_bytes()).unwrap().len(),
        MAX_RESULTS
    );
    let endless = format!(
        "<a href=\"/library/x\"><h2>x</h2>{}",
        "<span>1b</span>".repeat(100_000)
    );
    let found = parse(endless.as_bytes()).unwrap();
    assert!(found[0].sizes.len() <= 1);
}
