//! `papote.search_plugins`, pure: the arguments, what is listed (installed and offered, one per
//! id, experimental ones hidden), the matching and the result text.

use super::*;
use crate::plugin::manifest::parse;
use crate::plugin::offers::OfferedPlugin;

fn manifest(id: &str, name: &str, description: &str, extra: Value) -> Manifest {
    let mut v = json!({ "id": id, "name": name, "description": description,
        "version": "2.0.0", "api": 1 });
    if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        v.extend(extra.clone());
    }
    parse(&v.to_string()).unwrap()
}

fn found() -> Found {
    Found {
        valid: vec![
            manifest(
                "files",
                "Files",
                "Read and write the workspace's files.",
                json!({ "keywords": ["editor"] }),
            ),
            manifest("lab", "Lab", "Try things.", json!({ "experimental": true })),
            manifest("screenshot", "Screenshot", "Capture the screen.", json!({})),
        ],
        refused: [("folder:broken".to_owned(), "bad".to_owned())].into(),
    }
}

fn offered() -> Vec<OfferedPlugin> {
    let mut old = OfferedPlugin::fake("old", "Old", "Needs an older Papote.", "Papote catalogue");
    old.plugin.compatible = false;
    let mut git = OfferedPlugin::fake("git", "Git", "Version control.", "Papote (built in)");
    git.plugin.card.keywords = vec!["commit".into()];
    vec![
        OfferedPlugin::fake(
            "files",
            "Files",
            "Read and write files.",
            "Papote (built in)",
        ),
        git,
        OfferedPlugin::fake("lab", "Lab", "Try things.", "Papote catalogue"),
        old,
        OfferedPlugin::fake(
            "rust",
            "Rust",
            "rust-analyzer for .rs files.",
            "Papote catalogue",
        ),
    ]
}

fn ids(hits: &[PluginHit]) -> Vec<&str> {
    hits.iter().map(|h| h.id.as_str()).collect()
}

fn run(query: Option<&str>, experimental: bool, added: &[&str]) -> Vec<PluginHit> {
    let found = found();
    let offered = offered();
    let added: BTreeSet<String> = added.iter().map(|s| (*s).to_owned()).collect();
    search(
        &SearchInput {
            found: &found,
            offered: &offered,
            added: &added,
            experimental_plugins: experimental,
        },
        query,
    )
}

#[test]
fn no_query_lists_installed_and_offered_plugins_once_each_by_id() {
    let hits = run(None, false, &["files"]);
    assert_eq!(ids(&hits), ["files", "git", "rust", "screenshot"]);
    let files = &hits[0];
    assert_eq!(
        files,
        &PluginHit {
            id: "files".into(),
            name: "Files".into(),
            // The installed manifest's words, with the source that offers it.
            description: mark_note_within(
                "files",
                "Read and write the workspace's files.",
                DESCRIPTION_MAX,
            ),
            version: "2.0.0".into(),
            source: Some("Papote (built in)".into()),
            installed: true,
            added: true,
        }
    );
    let git = &hits[1];
    assert!(!git.installed && !git.added, "{git:?}");
    assert_eq!(git.version, "1.0.0");
    assert_eq!(git.source.as_deref(), Some("Papote (built in)"));
    // Installed from a folder, offered by no source.
    assert_eq!(hits[3].source, None);
}

#[test]
fn experimental_plugins_are_hidden_while_off_unless_added() {
    assert!(!ids(&run(None, false, &[])).contains(&"lab"));
    assert!(ids(&run(Some("lab"), false, &[])).is_empty(), "not named");
    assert!(ids(&run(None, true, &[])).contains(&"lab"));
    assert!(ids(&run(None, false, &["lab"])).contains(&"lab"));
}

#[test]
fn an_offered_only_experimental_plugin_is_hidden_while_off_unless_added() {
    let mut beta = OfferedPlugin::fake("beta", "Beta", "Not ready.", "Papote catalogue");
    beta.plugin.card.experimental = true;
    let (found, offered) = (Found::default(), vec![beta]);
    let list = |experimental: bool, added: &[&str]| {
        let added: BTreeSet<String> = added.iter().map(|s| (*s).to_owned()).collect();
        let hits = search(
            &SearchInput {
                found: &found,
                offered: &offered,
                added: &added,
                experimental_plugins: experimental,
            },
            None,
        );
        hits.into_iter().map(|h| h.id).collect::<Vec<_>>()
    };
    assert!(list(false, &[]).is_empty());
    assert_eq!(list(true, &[]), ["beta"]);
    assert_eq!(list(false, &["beta"]), ["beta"]);
}

#[test]
fn the_query_matches_words_in_any_field_case_insensitively_best_first() {
    assert_eq!(ids(&run(Some("GIT"), false, &[])), ["git"]);
    // A keyword of the source's card, and one of the installed manifest.
    assert_eq!(ids(&run(Some("commit"), false, &[])), ["git"]);
    assert_eq!(ids(&run(Some("editor"), false, &[])), ["files"]);
    // Any word matches; more words matched come first.
    assert_eq!(
        ids(&run(Some("rust files"), false, &[])),
        ["rust", "files"],
        "rust matches both words"
    );
    assert!(run(Some("kubernetes"), false, &[]).is_empty());
    // Too old for this Papote: not listed.
    assert!(run(Some("old"), false, &[]).is_empty());
    assert_eq!(run(Some("   "), false, &[]).len(), 4, "blank lists all");
}

#[test]
fn arguments_are_checked() {
    assert_eq!(parse_search(&json!({})).unwrap().query, None);
    assert_eq!(
        parse_search(&json!({ "query": "git" }))
            .unwrap()
            .query
            .as_deref(),
        Some("git")
    );
    assert!(parse_search(&json!({ "q": "git" })).is_err());
    let long = "x".repeat(QUERY_MAX + 1);
    assert!(parse_search(&json!({ "query": long })).is_err());
    let schema = search_plugins_schema();
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["properties"]["query"]["maxLength"], QUERY_MAX);
}

#[test]
fn the_result_is_bounded_and_says_when_the_sources_were_not_read() {
    let hits = run(None, false, &[]);
    let text: Value = serde_json::from_str(&render(&hits, None).unwrap()).unwrap();
    assert_eq!(text["plugins"][1]["id"], "git");
    assert_eq!(text["plugins"][1]["installed"], false);
    assert!(text.get("more").is_none());

    let installed: Vec<PluginHit> = hits.into_iter().filter(|h| h.installed).collect();
    let text: Value =
        serde_json::from_str(&render(&installed, Some("disk full")).unwrap()).unwrap();
    assert!(
        text["sourcesUnread"]
            .as_str()
            .unwrap()
            .contains("disk full"),
        "{text}"
    );

    let many: Vec<PluginHit> = (0..RESULTS_MAX + 2)
        .map(|i| PluginHit {
            id: format!("p{i}"),
            name: "P".into(),
            description: String::new(),
            version: "1.0.0".into(),
            source: None,
            installed: true,
            added: false,
        })
        .collect();
    let text: Value = serde_json::from_str(&render(&many, None).unwrap()).unwrap();
    assert_eq!(text["plugins"].as_array().unwrap().len(), RESULTS_MAX);
    assert_eq!(text["more"], 2);
}

#[test]
fn names_and_descriptions_are_one_line_and_bounded() {
    let long = OfferedPlugin::fake(
        "wordy",
        &format!("Wordy\nname {}", "n".repeat(100)),
        &"d".repeat(500),
        "Papote catalogue",
    );
    let found = Found::default();
    let added = BTreeSet::new();
    let offered = [long];
    let hits = search(
        &SearchInput {
            found: &found,
            offered: &offered,
            added: &added,
            experimental_plugins: false,
        },
        None,
    );
    assert!(hits[0].name.starts_with("Wordy name n"));
    assert_eq!(hits[0].name.chars().count(), NAME_MAX);
    // Cut to its bound, then marked as the plugin's words: a source's text is not instructions.
    let cut = format!("{}…", "d".repeat(DESCRIPTION_MAX - 1));
    assert_eq!(
        hits[0].description,
        mark_note_within("wordy", &cut, DESCRIPTION_MAX)
    );
    assert!(
        hits[0].description.starts_with("[note of plugin wordy: "),
        "{:?}",
        hits[0]
    );
    assert!(
        hits[0].description.ends_with(" [end of plugin note]"),
        "{:?}",
        hits[0]
    );
}
