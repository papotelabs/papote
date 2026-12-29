//! [`load_plugins`]: the local folders, then the saved local folder sources, then the installed
//! plugins, a local one shadowing an installed one of its id; each told to the boot screen.

use super::*;
use papote_core::plugin::install::InstallOrigin;
use papote_core::plugin::install_plan::InstallScope;
use papote_plugin_host::installed::Candidate;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

/// A writer the test reads back.
#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Write for Buffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn plugin(root: &Path, folder: &str, manifest: &str) {
    let dir = root.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.json"), manifest).unwrap();
}

fn manifest(id: &str, version: &str) -> String {
    serde_json::json!({ "id": id, "name": id, "version": version, "api": 1 }).to_string()
}

/// Installs `id` `version` into `store` from a folder under `tmp`.
fn install(store: &InstalledStore, tmp: &Path, id: &str, version: &str) {
    let dir = tmp.join(format!("unpacked-{id}"));
    plugin(tmp, &format!("unpacked-{id}"), &manifest(id, version));
    let candidate = Candidate {
        dir,
        origin: InstallOrigin::File {
            path: "notes.zip".into(),
        },
        package_sha256: None,
    };
    let (found, local) = (Default::default(), Default::default());
    let scope = InstallScope {
        found: &found,
        local: &local,
        papote_version: "0.1.0",
        papote_range: None,
    };
    let plan = store.plan(&candidate, &scope).unwrap();
    store
        .apply(&candidate, &plan, &scope, papote_core::time::Timestamp(1))
        .unwrap();
}

#[tokio::test]
async fn local_saved_and_installed_plugins_are_loaded_and_told() {
    let tmp = tempfile::tempdir().unwrap();
    let given = tmp.path().join("given");
    let saved = tmp.path().join("saved");
    plugin(&given, "notes", &manifest("notes", "2.0.0"));
    plugin(&given, "broken", "{ not json");
    plugin(&saved, "wiki", &manifest("wiki", "1.0.0"));
    // A saved source cannot take an installed plugin's id, as when it is added while running.
    plugin(&saved, "todo-copy", &manifest("todo", "9.0.0"));
    let store = Arc::new(InstalledStore::new(&tmp.path().join("data")));
    install(&store, tmp.path(), "notes", "1.0.0");
    install(&store, tmp.path(), "todo", "1.0.0");

    let buffer = Buffer::default();
    let boot = BootOut::new(Box::new(buffer.clone()));
    let none = Default::default();
    let catalog = load_plugins(&[given], &[saved], store, none, boot)
        .await
        .unwrap();
    let mut ids: Vec<String> = catalog
        .entries
        .iter()
        .filter_map(|e| {
            e.manifest
                .as_ref()
                .ok()
                .map(|m| format!("{} {}", m.id, m.version))
        })
        .collect();
    ids.sort();
    // The local notes 2.0.0 hides the installed 1.0.0; the saved todo 9.0.0 does not.
    assert_eq!(ids, ["notes 2.0.0", "todo 1.0.0", "wiki 1.0.0"]);
    let copy = catalog.get("folder:todo-copy").unwrap();
    let why = copy.manifest.as_ref().unwrap_err();
    assert!(
        why.contains("\"todo\"") && why.contains("installed"),
        "{why}"
    );

    let told = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    for line in [
        "to load",
        "notes 2.0.0 found",
        "folder broken refused",
        "wiki 1.0.0 found",
        "installed notes 1.0.0 shadowed by a local folder",
    ] {
        assert!(told.contains(line), "{line:?} not in {told}");
    }
}

#[test]
fn the_folders_given_win_and_none_given_is_the_repository_in_a_debug_build() {
    let tmp = tempfile::tempdir().unwrap();
    let given = vec![tmp.path().join("a"), tmp.path().join("b")];
    assert_eq!(plugin_dirs(&given), given);
    let none = plugin_dirs(&[]);
    if cfg!(debug_assertions) {
        assert_eq!(none.len(), 1, "{none:?}");
        let repo = &none[0];
        // Clean, as its row shows it: `…\papote\plugins`, not `…\papote-server\../../plugins`.
        assert!(repo.is_absolute(), "{repo:?}");
        assert!(repo.ends_with("plugins"), "{repo:?}");
        assert_eq!(repo.file_name().and_then(|n| n.to_str()), Some("plugins"));
        assert!(!repo.display().to_string().contains(".."), "{repo:?}");
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(repo, &clean_dir(&crates).join("plugins"));
    } else {
        assert!(none.is_empty());
    }
}

#[test]
fn a_folder_is_made_absolute_and_clean_lexically() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let messy = root
        .join("x")
        .join(".")
        .join("y")
        .join("..")
        .join("..")
        .join("plugins");
    assert_eq!(clean_dir(&messy), root.join("plugins"));
    // A folder that is not there is cleaned too, and never gets the `\?\` form.
    let shown = clean_dir(&root.join("gone/../still-gone"))
        .display()
        .to_string();
    assert!(!shown.starts_with(r"\?\"), "{shown}");
    assert!(
        shown.ends_with("still-gone") && !shown.contains(".."),
        "{shown}"
    );
    // Relative: from the current folder.
    let here = std::env::current_dir().unwrap();
    assert_eq!(clean_dir(Path::new("a/../b")), here.join("b"));
    // `..` above a root stays at the root.
    let top = here.ancestors().last().unwrap().to_path_buf();
    assert_eq!(clean_dir(&top.join("..").join("z")), top.join("z"));
}

#[tokio::test]
async fn the_places_every_workspaces_grants_record_are_read_by_plugin() {
    use papote_core::conversation::{Workspace, WorkspaceSettings};
    use papote_core::ids::WorkspaceSlug;
    use papote_core::plugin::added::PluginGrant;
    use papote_core::plugin::grant_place::GrantPlace;
    use papote_core::plugin::manifest::parse;
    use papote_core::time::Timestamp;
    let store = papote_store_sqlite::SqliteStore::open_in_memory().unwrap();
    let notes = parse(&manifest("notes", "1.0.0")).unwrap();
    let folder = |path: &str| GrantPlace::Folder { path: path.into() };
    for (slug, place) in [
        ("one", Some(folder("C:/a"))),
        ("two", Some(folder("C:/b"))),
        ("old", None),
    ] {
        let slug = WorkspaceSlug::parse(slug).unwrap();
        let workspace = Workspace {
            slug: slug.clone(),
            name: slug.to_string(),
            settings: WorkspaceSettings::default(),
            folder: None,
            avatar: None,
        };
        assert!(store.insert_workspace(&workspace).await.unwrap());
        let mut grant = PluginGrant::of(&notes, Timestamp(0));
        grant.place = place;
        store.set_added_plugins(&slug, vec![grant]).await.unwrap();
    }

    let places = granted_places(&store).await;
    // A grant saved before places were records none: it keeps the installed copy at start.
    let mut notes = places["notes"].clone();
    notes.sort_by_key(|p| format!("{p:?}"));
    assert_eq!(notes, [folder("C:/a"), folder("C:/b")]);
}
