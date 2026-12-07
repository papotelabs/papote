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
