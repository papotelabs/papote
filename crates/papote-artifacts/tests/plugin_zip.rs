//! `add-plugin` on real repositories in temp folders: a plugin package is the install zip, read
//! by the installer's own reader, its id, version, range and card taken from its `plugin.json`;
//! `--id`, `--version` and `--papote` are checks; anything the installer would refuse is refused
//! with the repository left as it was.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.

use crate::common;

use common::{make_key, one_key_for_all, plugin_zip, zip};
use papote_artifacts::ops;
use papote_artifacts::ops_plugin::{PluginChecks, add_plugin};
use papote_artifacts::record::Channel;
use papote_artifacts::repo::{Keys, Repo};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const LOGO: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";

/// A new repository with one key for every role, and a build folder.
struct Setup {
    tmp: TempDir,
    repo: Repo,
    keys: Keys,
}

impl Setup {
    async fn new() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let key = make_key(tmp.path(), "all");
        let repo = Repo::at(&tmp.path().join("repo")).unwrap();
        ops::init(&repo, &one_key_for_all(&key)).await.unwrap();
        let keys = Keys::read(&repo, std::slice::from_ref(&key)).await.unwrap();
        std::fs::create_dir_all(tmp.path().join("build")).unwrap();
        Setup { tmp, repo, keys }
    }

    fn build(&self) -> PathBuf {
        self.tmp.path().join("build")
    }

    async fn add(&self, package: &Path, checks: &PluginChecks) -> Result<Vec<String>, String> {
        add_plugin(
            &self.repo,
            &self.keys,
            package,
            Channel::Beta,
            checks,
            false,
        )
        .await
        .map_err(|e| e.to_string())
    }

    /// The signed `custom` of the target `name`, from `targets.json` as written.
    fn custom(&self, name: &str) -> Value {
        let path = self.repo.dir().join("metadata").join("targets.json");
        let targets: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        targets["signed"]["targets"][name]["custom"].clone()
    }

    /// Every file under the repository folder with its content, to prove nothing changed.
    fn snapshot(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.push((p.clone(), std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(self.repo.dir(), &mut out);
        out.sort();
        out
    }
}

/// The checks of `id`, `version` and `papote`, each given.
fn checks(id: &str, version: &str, papote: Option<&str>) -> PluginChecks {
    PluginChecks {
        id: Some(id.into()),
        version: Some(version.into()),
        papote: papote.map(str::to_string),
        ..PluginChecks::default()
    }
}

#[tokio::test]
async fn a_valid_zip_publishes_its_manifest_card_logo_and_date() {
    let s = Setup::new().await;
    let manifest = json!({
        "id": "wiki",
        "name": "Wiki",
        "description": "Pages for the team.",
        "category": "Docs",
        "version": "1.2.0",
        "api": 1,
        "papote": ">=0.2.0 <0.4.0",
        "logo": "logo.svg",
        "icon": "book-open",
        "mark": { "colouring": "fig", "pieces": [
            { "tone": "accent", "points": [[0, 0], [16, 0], [8, 12.5]] }] },
        "publisher": { "name": "Papote Labs" },
        "keywords": ["docs", "notes"]
    })
    .to_string();
    // One top folder, a Finder zip's extras, and a file plugin.json does not name.
    let package = zip(
        &s.build(),
        "wiki-1.2.0.zip",
        &[
            ("wiki/", b""),
            ("wiki/plugin.json", manifest.as_bytes()),
            ("wiki/logo.svg", LOGO),
            ("wiki/.DS_Store", b"junk"),
            ("wiki/scratch.txt", b"left behind by the installer"),
            ("__MACOSX/wiki/._plugin.json", b"junk"),
        ],
    );
    let all_agree = checks("wiki", "1.2.0", Some(">=0.2.0 <0.4.0"));
    let added = add_plugin(&s.repo, &s.keys, &package, Channel::Beta, &all_agree, true)
        .await
        .unwrap();
    assert_eq!(
        added,
        vec![
            "plugins/wiki/1.2.0/wiki-1.2.0.zip",
            "plugins/wiki/1.2.0/logo.svg"
        ]
    );

    let custom = s.custom("plugins/wiki/1.2.0/wiki-1.2.0.zip");
    assert_eq!(custom["channel"], "beta");
    assert_eq!(custom["yanked"], false);
    assert_eq!(custom["papote"], ">=0.2.0 <0.4.0");
    assert_eq!(custom["name"], "Wiki");
    assert_eq!(custom["description"], "Pages for the team.");
    assert_eq!(custom["category"], "Docs");
    assert_eq!(custom["publisher"], "Papote Labs");
    assert_eq!(custom["keywords"], json!(["docs", "notes"]));
    assert_eq!(custom["logo"], "plugins/wiki/1.2.0/logo.svg");
    assert_eq!(custom["security"], true);
    assert_eq!(custom["icon"], "book-open");
    // Text, not an object: signed metadata takes no floats.
    let mark: serde_json::Value = serde_json::from_str(custom["mark"].as_str().unwrap()).unwrap();
    assert_eq!(mark["colouring"], "fig");
    assert_eq!(mark["pieces"][0]["tone"], "accent");
    assert_eq!(mark["pieces"][0]["points"][2], json!([8.0, 12.5]));
    let published = custom["published"].as_str().unwrap();
    assert!(
        published.parse::<jiff::Timestamp>().is_ok(),
        "published {published:?} is RFC 3339"
    );

    let logo = s.custom("plugins/wiki/1.2.0/logo.svg");
    assert_eq!(logo["channel"], "beta");
    assert_eq!(logo["published"], published);
    assert!(logo.get("name").is_none(), "the card is the zip's alone");
    let targets = s.repo.dir().join("targets/plugins/wiki/1.2.0");
    assert_eq!(std::fs::read(targets.join("logo.svg")).unwrap(), LOGO);
    assert_eq!(
        std::fs::read(targets.join("wiki-1.2.0.zip")).unwrap(),
        std::fs::read(&package).unwrap(),
        "the zip is published as given"
    );

    // Promote moves the version folder, logo included, and keeps the card.
    ops::promote(&s.repo, &s.keys, "plugins/wiki/1.2.0", Channel::Stable)
        .await
        .unwrap();
    let custom = s.custom("plugins/wiki/1.2.0/wiki-1.2.0.zip");
    assert_eq!(custom["channel"], "stable");
    assert_eq!(custom["keywords"], json!(["docs", "notes"]));
    assert_eq!(s.custom("plugins/wiki/1.2.0/logo.svg")["channel"], "stable");

    let again = s.add(&package, &PluginChecks::default()).await;
    assert!(again.unwrap_err().contains("immutable"));
}

#[tokio::test]
async fn without_checks_the_manifest_alone_decides() {
    let s = Setup::new().await;
    let package = plugin_zip(&s.build(), "notes", "0.1.0", None);
    let added = s.add(&package, &PluginChecks::default()).await.unwrap();
    assert_eq!(added, vec!["plugins/notes/0.1.0/notes-0.1.0.zip"]);
    let custom = s.custom(&added[0]);
    assert_eq!(custom["name"], "notes");
    for absent in [
        "papote", "logo", "security", "keywords", "category", "icon", "mark",
    ] {
        assert!(custom.get(absent).is_none(), "{absent} was written");
    }
    assert!(custom["published"].is_string());
}

#[tokio::test]
async fn checks_that_disagree_with_plugin_json_refuse_it() {
    let s = Setup::new().await;
    let package = plugin_zip(&s.build(), "wiki", "1.0.0", Some(">=0.3.0"));
    let bare = plugin_zip(&s.build(), "bare", "1.0.0", None);
    let before = s.snapshot();
    let attempts = [
        (&package, checks("notes", "1.0.0", None), "--id"),
        (&package, checks("wiki", "1.0.1", None), "--version"),
        (&package, checks("wiki", "1.0", None), "--version"),
        (
            &package,
            checks("wiki", "1.0.0", Some(">=0.4.0")),
            "--papote",
        ),
        (&bare, checks("bare", "1.0.0", Some(">=0.3.0")), "--papote"),
    ];
    for (zip, checks, flag) in attempts {
        let err = s.add(zip, &checks).await.unwrap_err();
        assert!(err.contains(flag), "{checks:?}: {err}");
    }
    assert_eq!(s.snapshot(), before, "a refused add changed the repository");
    // The same checks, agreeing, pass.
    s.add(&package, &checks("wiki", "1.0.0", Some(">=0.3.0")))
        .await
        .unwrap();
}

#[tokio::test]
async fn publisher_and_reviewed_are_signed_in_the_record() {
    let s = Setup::new().await;
    // The manifest names a publisher: `--publisher` overrides it.
    let own = json!({
        "id": "wiki", "name": "Wiki", "version": "1.0.0", "api": 1,
        "publisher": { "name": "Papote" }
    })
    .to_string();
    let package = zip(&s.build(), "wiki.zip", &[("plugin.json", own.as_bytes())]);
    let asked = PluginChecks {
        publisher: Some("Acme Labs".into()),
        reviewed: true,
        ..PluginChecks::default()
    };
    let added = s.add(&package, &asked).await.unwrap();
    let custom = s.custom(&added[0]);
    assert_eq!(custom["publisher"], "Acme Labs");
    assert_eq!(custom["reviewed"], true);
    // The signed targets read back as the record, through the repository's own reader.
    let mut map = std::collections::HashMap::new();
    for (k, v) in custom.as_object().unwrap() {
        map.insert(k.clone(), v.clone());
    }
    let record = papote_artifacts::record::Record::read(&map)
        .unwrap()
        .unwrap();
    assert_eq!(record.card.publisher.as_deref(), Some("Acme Labs"));
    assert!(record.card.reviewed);

    // Without the options: the manifest's publisher, and no `reviewed` field.
    let other = json!({
        "id": "notes", "name": "Notes", "version": "1.0.0", "api": 1,
        "publisher": { "name": "Papote" }
    })
    .to_string();
    let package = zip(
        &s.build(),
        "notes.zip",
        &[("plugin.json", other.as_bytes())],
    );
    let added = s.add(&package, &PluginChecks::default()).await.unwrap();
    let custom = s.custom(&added[0]);
    assert_eq!(custom["publisher"], "Papote");
    assert!(custom.get("reviewed").is_none());
}

#[tokio::test]
async fn a_publisher_that_is_not_one_short_line_is_refused() {
    let s = Setup::new().await;
    let package = plugin_zip(&s.build(), "wiki", "1.0.0", None);
    let before = s.snapshot();
    for bad in [
        "p".repeat(papote_core::plugin::store_page::MAX_PUBLISHER_NAME + 1),
        "  ".into(),
        "Acme\nLabs".into(),
    ] {
        let checks = PluginChecks {
            publisher: Some(bad.clone()),
            ..PluginChecks::default()
        };
        let err = s.add(&package, &checks).await.unwrap_err();
        assert!(err.contains("--publisher"), "{bad:?}: {err}");
    }
    assert_eq!(s.snapshot(), before, "a refused add changed the repository");
}

#[tokio::test]
async fn what_the_installer_refuses_is_not_published() {
    let s = Setup::new().await;
    let b = s.build();
    let ok = json!({ "id": "wiki", "name": "Wiki", "version": "1.0.0", "api": 1 }).to_string();
    let ok = ok.as_bytes();
    let not_a_zip = b.join("garbage.zip");
    std::fs::write(&not_a_zip, "not a zip").unwrap();
    let folder = b.join("folder.zip");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plugin.json"), ok).unwrap();
    let bad_version =
        json!({ "id": "wiki", "name": "Wiki", "version": "1.0", "api": 1 }).to_string();
    let names_a_missing_logo =
        json!({ "id": "wiki", "name": "Wiki", "version": "1.0.0", "api": 1, "logo": "logo.svg" })
            .to_string();
    let cases: Vec<(PathBuf, &str)> = vec![
        (not_a_zip, "not a zip"),
        (folder, "not a file"),
        (zip(&b, "wiki.tar", &[("plugin.json", ok)]), ".zip"),
        (zip(&b, "empty.zip", &[("README.md", b"hi")]), "plugin.json"),
        (
            zip(&b, "two.zip", &[("a/plugin.json", ok), ("b/x.txt", b"x")]),
            "plugin.json",
        ),
        (
            zip(&b, "deep.zip", &[("a/b/plugin.json", ok)]),
            "plugin.json",
        ),
        (
            zip(&b, "slip.zip", &[("plugin.json", ok), ("../evil", b"x")]),
            "unpacked safely",
        ),
        (
            zip(&b, "bad.zip", &[("plugin.json", bad_version.as_bytes())]),
            "plugin.json is refused",
        ),
        (
            zip(
                &b,
                "missing.zip",
                &[("plugin.json", names_a_missing_logo.as_bytes())],
            ),
            "logo.svg",
        ),
    ];
    let before = s.snapshot();
    for (package, why) in cases {
        let err = s.add(&package, &PluginChecks::default()).await.unwrap_err();
        assert!(err.contains(why), "{}: {err}", package.display());
    }
    assert_eq!(s.snapshot(), before, "a refused add changed the repository");
}
