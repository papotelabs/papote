use super::*;
use papote_core::plugin::sandbox::Access;

fn roots(dir: &Path) -> Vec<GrantedRoot> {
    vec![GrantedRoot {
        path: dir.to_path_buf(),
        access: Access::Read,
    }]
}

#[test]
fn an_id_is_a_short_plain_word() {
    assert!(check_id("files-1.a_b").is_ok());
    assert!(check_id("").is_err());
    assert!(check_id("a b").is_err());
    assert!(check_id(&"x".repeat(MAX_ID + 1)).is_err());
}

#[test]
fn a_relative_path_cannot_leave_its_folder() {
    assert_eq!(
        relative("a/b.txt").unwrap(),
        PathBuf::from("a").join("b.txt")
    );
    assert_eq!(relative("a\\b/").unwrap(), PathBuf::from("a").join("b"));
    for bad in ["", "..", "a/../b", "a//b", "./a", "C:x", "a\0b"] {
        assert!(relative(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_target_is_placed_under_the_first_root_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let roots = roots(dir.path());
    let t = target_of(&roots, "src/a.rs").unwrap();
    assert!(t.path.starts_with(fs_read::normalise(dir.path())));
    assert_eq!(t.named, "src/a.rs");
    let other = tempfile::tempdir().unwrap();
    let outside = other.path().join("x").to_string_lossy().into_owned();
    assert!(target_of(&roots, &outside).is_err());
    assert!(target_of(&roots, "../x").is_err());
}

#[test]
fn a_dot_names_the_first_root_itself_and_no_other_dot_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let mut granted = roots(dir.path());
    granted.extend(roots(other.path()));
    let t = target_of(&granted, ".").unwrap();
    assert_eq!(t.path, fs_read::normalise(dir.path()));
    assert_eq!(t.root, dir.path());
    assert_eq!(t.named, ".");
    for bad in ["", "./a", "a/./b", "a/.", "./", ".\\", "..", "./.."] {
        assert!(target_of(&granted, bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_signature_follows_a_file_and_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("a.txt");
    assert_eq!(signature(root, &file), 0, "not there yet");
    std::fs::write(&file, "one").unwrap();
    let first = signature(root, &file);
    assert_ne!(first, 0);
    std::fs::write(&file, "three").unwrap();
    assert_ne!(signature(root, &file), first, "its size changed");
    let folder = signature(root, root);
    std::fs::write(root.join("b.txt"), "").unwrap();
    assert_ne!(signature(root, root), folder, "an entry came");
}

#[test]
fn past_the_cap_the_entries_looked_at_are_the_first_by_name_and_the_rest_counted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["c", "a", "b", "d"] {
        std::fs::write(root.join(name), "x").unwrap();
    }
    let first = signature_capped(root, root, 2);
    assert_eq!(
        signature_capped(root, root, 2),
        first,
        "the same folder, the same signature"
    );
    // An entry that sorts past the cap still changes it, by the count.
    std::fs::write(root.join("z"), "").unwrap();
    let more = signature_capped(root, root, 2);
    assert_ne!(more, first);
    // One past the cap growing does not; one before it does.
    std::fs::write(root.join("z"), "longer").unwrap();
    assert_eq!(signature_capped(root, root, 2), more);
    std::fs::write(root.join("a"), "longer").unwrap();
    assert_ne!(signature_capped(root, root, 2), more);
}

#[test]
fn a_watch_holds_only_while_its_paths_are_granted() {
    let dir = tempfile::tempdir().unwrap();
    let granted = roots(dir.path());
    let targets = vec![target_of(&granted, "src/a.rs").unwrap()];
    let again = still_granted(&granted, &targets).unwrap();
    assert_eq!(again[0].path, targets[0].path);
    // The folder revoked, or another granted instead: the watch ends.
    assert!(still_granted(&[], &targets).is_none());
    let other = tempfile::tempdir().unwrap();
    assert!(still_granted(&roots(other.path()), &targets).is_none());
}

#[tokio::test]
async fn release_ends_a_connections_watches_and_only_its_own() {
    let watches = FsWatches::default();
    let key = |conn: u64, id: &str| {
        let ws = WorkspaceSlug::parse("default").unwrap();
        (conn, ws, "files".to_owned(), id.to_owned())
    };
    let idle = || tokio::spawn(std::future::pending::<()>());
    for i in 0..MAX_WATCHES {
        assert!(watches.start(key(1, &format!("w{i}")), idle()).is_ok());
    }
    assert!(watches.start(key(1, "one-more"), idle()).is_err());
    // The same id replaces its watch: no place taken.
    assert!(watches.start(key(1, "w0"), idle()).is_ok());
    assert!(watches.start(key(2, "w0"), idle()).is_ok());
    assert_eq!((watches.count(1), watches.count(2)), (MAX_WATCHES, 1));
    watches.release(1);
    assert_eq!((watches.count(1), watches.count(2)), (0, 1));
}
