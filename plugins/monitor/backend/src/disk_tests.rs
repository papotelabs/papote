use super::*;
use crate::walk::tests::folder_link;
use std::fs;

fn file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// A data folder as the code lays it out, a log folder and one workspace.
pub fn layout(root: &Path) -> Places {
    let d = root.join("app.papote");
    file(&d.join("papote.db"), 1000);
    file(&d.join("papote.db-wal"), 200);
    file(&d.join("papote.db-shm"), 30);
    file(&d.join("papote.db.before-v17.20261203T235820Z.sqlite"), 400);
    file(&d.join("plugin-data/dev/git/state.json"), 50);
    file(&d.join("plugin-data/other/wiki/x"), 5);
    file(&d.join("plugin-cache/dev/rust/index"), 2_000_000);
    file(&d.join("plugins/git/plugin.json"), 10);
    file(&d.join("compiled/git/c.bin"), 300);
    file(&d.join("compiled/wiki/c.bin"), 100);
    file(&d.join("plugin-dev/monitor/m.exe"), 60);
    file(&d.join("plugin-incoming/1-0/package/p"), 4);
    file(&d.join("claude-code/tmp/conv-1/img.png"), 70);
    file(&d.join("claude-code/tmp/conv-2/img.png"), 30);
    file(&d.join("claude-code/home/settings.json"), 8);
    file(&d.join("browser/profile/x"), 9);
    file(&d.join("papote.lock"), 0);
    let logs = root.join("logs");
    file(&logs.join("papote.log"), 120);
    file(&logs.join("papote.old.log"), 80);
    file(&logs.join("dev/papote.log"), 999);
    let ws = root.join("proj");
    file(&ws.join(".papote/work/feat-a/target/big"), 3_000_000);
    file(&ws.join(".papote/work/feat-b/README.md"), 20);
    file(&ws.join(".papote/mockups/monitor/disk.html"), 15);
    file(&ws.join(".papote/mockups/a.ui.json"), 5);
    file(&ws.join(".papote/design/notes.md"), 1);
    file(&ws.join("src/main.rs"), 77);
    Places {
        data_folder: d,
        source: Source::CommandLine,
        log_folder: Some(logs),
        workspaces: vec![(ws, Some("dev".into()))],
    }
}

fn part(m: &Measurement, c: Category) -> (u64, u64) {
    let p = m.parts[&c];
    (p.size, p.items)
}

#[test]
fn sorts_the_data_folder_into_the_wikis_categories() {
    let tmp = tempfile::tempdir().unwrap();
    let places = layout(tmp.path());
    let m = measure(&places, 7);
    assert!(m.found);
    assert_eq!(m.at, 7);
    assert_eq!(part(&m, Category::Store), (1630, 4), "4 files");
    assert_eq!(
        part(&m, Category::PluginData),
        (2_000_055, 2),
        "2 workspaces"
    );
    assert_eq!(
        part(&m, Category::Plugins),
        (474, 4),
        "git, wiki, monitor, 1-0"
    );
    assert_eq!(part(&m, Category::ClaudeTmp), (100, 2), "2 conversations");
    assert_eq!(
        part(&m, Category::Logs),
        (200, 2),
        "only the app's two files"
    );
    assert_eq!(
        part(&m, Category::Other),
        (17, 3),
        "claude-code/home, browser, papote.lock"
    );
    assert_eq!(
        m.data_folder_size(),
        1630 + 2_000_055 + 474 + 100 + 200 + 17
    );
    assert_eq!(m.unreadable, 0);
}

#[test]
fn workspaces_are_apart_from_the_data_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let m = measure(&layout(tmp.path()), 7);
    assert_eq!(part(&m, Category::Worktrees), (3_000_020, 2), "2 worktrees");
    assert_eq!(
        part(&m, Category::Mockups),
        (20, 2),
        "2 files, not .papote/design"
    );
    assert_eq!(m.workspaces.len(), 1);
    let w = &m.workspaces[0];
    assert_eq!(w.slug.as_deref(), Some("dev"));
    assert_eq!((w.worktrees.size, w.mockups.items), (3_000_020, 2));
    assert_eq!(m.workspaces_size(), 3_000_040);
    assert!(
        m.data_folder_size() < 3_000_000,
        "not in the data folder's total"
    );
}

#[test]
fn keeps_large_items_with_their_category() {
    let tmp = tempfile::tempdir().unwrap();
    let places = layout(tmp.path());
    let m = measure(&places, 7);
    let find = |rel: &str| {
        m.items
            .iter()
            .find(|i| i.node.path.ends_with(rel))
            .map(|i| i.category)
    };
    assert_eq!(find("plugin-cache/dev/rust"), Some(Category::PluginData));
    assert_eq!(find("work/feat-a/target"), Some(Category::Worktrees));
    assert_eq!(
        find("plugin-cache/dev/rust/index"),
        None,
        "deeper than the levels kept"
    );
    assert_eq!(find("papote.db"), None, "under the floor");
}

#[test]
fn a_missing_data_folder_is_empty_not_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let places = Places {
        data_folder: tmp.path().join("gone"),
        source: Source::Default,
        log_folder: None,
        workspaces: vec![],
    };
    let m = measure(&places, 1);
    assert!(!m.found);
    assert_eq!(m.data_folder_size(), 0);
    assert_eq!(
        m.parts.len(),
        Category::ALL.len(),
        "every category is there"
    );
}

#[test]
fn a_junction_in_a_worktree_is_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let places = layout(tmp.path());
    let ws = &places.workspaces[0].0;
    let modules = ws.join(".papote/work/feat-b/node_modules");
    fs::create_dir_all(&modules).unwrap();
    if !folder_link(&places.data_folder, &modules.join("dep")) {
        eprintln!("skipped: this system cannot make a folder link here");
        return;
    }
    let m = measure(&places, 7);
    assert_eq!(part(&m, Category::Worktrees).0, 3_000_020);
}

#[test]
fn categories_parse_and_say_where_they_are() {
    for c in Category::ALL {
        assert_eq!(Category::parse(c.as_str()), Some(c));
    }
    assert_eq!(Category::parse("design"), None);
    assert!(Category::Logs.in_data_folder());
    assert!(!Category::Mockups.in_data_folder());
}
