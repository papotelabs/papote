//! The undo copies and the calls, against a mover of the tests' own: nothing reaches the
//! system trash.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::broker::tests::broker;
use papote_core::plugin::sandbox::{Access, Preopen};

mod hostile;
mod limits;
mod swapped;

/// A mover that removes the item, as the trash does, and counts its calls.
fn removing(calls: &Mutex<Vec<PathBuf>>) -> impl Fn(&Path) -> Result<(), Failure> + '_ {
    move |p| {
        calls.lock().unwrap().push(p.to_owned());
        if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        }
        .map_err(|e| Failure::Failed(e.to_string()))
    }
}

struct Lab {
    _dir: tempfile::TempDir,
    ws: PathBuf,
    undo: Undo,
}

fn lab() -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(ws.join("src/deep")).unwrap();
    std::fs::write(ws.join("a.txt"), "alpha").unwrap();
    std::fs::write(ws.join("src/b.rs"), "fn b() {}").unwrap();
    std::fs::write(ws.join("src/deep/c.rs"), "fn c() {}").unwrap();
    let undo = Undo::new(dir.path().join("app/undo/acme/demo"));
    Lab {
        _dir: dir,
        ws,
        undo,
    }
}

#[test]
fn the_root_and_what_is_outside_are_refused() {
    let l = lab();
    let calls = Mutex::default();
    let mover = removing(&calls);
    let root = l.undo.trash("/workspace", &l.ws, &l.ws, &mover);
    assert!(matches!(root, Err(Failure::NotGranted(_))), "{root:?}");
    let outside = l.ws.parent().unwrap().join("other.txt");
    std::fs::write(&outside, "x").unwrap();
    let out = l
        .undo
        .trash("/workspace/../other.txt", &l.ws, &outside, &mover);
    assert!(matches!(out, Err(Failure::NotGranted(_))), "{out:?}");
    assert!(outside.exists() && calls.lock().unwrap().is_empty());
}

#[test]
fn a_missing_item_is_not_found() {
    let l = lab();
    let calls = Mutex::default();
    let r = l.undo.trash(
        "/workspace/no.txt",
        &l.ws,
        &l.ws.join("no.txt"),
        &removing(&calls),
    );
    assert!(matches!(r, Err(Failure::NotFound(_))), "{r:?}");
    let r = l.undo.trash(
        "/workspace/no/x.txt",
        &l.ws,
        &l.ws.join("no/x.txt"),
        &removing(&calls),
    );
    assert!(matches!(r, Err(Failure::NotFound(_))), "{r:?}");
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn a_link_in_the_middle_is_refused() {
    let l = lab();
    let outside = l.ws.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "s").unwrap();
    let link = l.ws.join("ln");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&outside, &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(&outside, &link);
    if made.is_err() {
        return; // No right to make links here: nothing to check.
    }
    let calls = Mutex::default();
    let r = l.undo.trash(
        "/workspace/ln/secret.txt",
        &l.ws,
        &link.join("secret.txt"),
        &removing(&calls),
    );
    assert!(matches!(r, Err(Failure::NotGranted(_))), "{r:?}");
    assert!(outside.join("secret.txt").exists() && calls.lock().unwrap().is_empty());
}

#[test]
fn a_file_goes_to_the_trash_and_comes_back() {
    let l = lab();
    let calls = Mutex::default();
    let item = l.ws.join("a.txt");
    let token = l
        .undo
        .trash("/workspace/a.txt", &l.ws, &item, &removing(&calls))
        .unwrap()
        .expect("a small file keeps an undo copy");
    assert!(!item.exists());
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        std::slice::from_ref(&item)
    );
    l.undo.restore(&token).unwrap();
    assert_eq!(std::fs::read_to_string(&item).unwrap(), "alpha");
    assert_eq!(l.undo.restore(&token), Err(Failure::Expired), "one use");
    assert!(!l.undo.root.join(&token).exists(), "the copy is gone");
}

#[test]
fn a_folder_goes_whole_and_comes_back_whole_even_into_a_missing_parent() {
    let l = lab();
    let calls = Mutex::default();
    let item = l.ws.join("src/deep");
    let token = l
        .undo
        .trash("/workspace/src/deep", &l.ws, &item, &removing(&calls))
        .unwrap()
        .unwrap();
    std::fs::remove_dir_all(l.ws.join("src")).unwrap();
    l.undo.restore(&token).unwrap();
    assert_eq!(
        std::fs::read_to_string(item.join("c.rs")).unwrap(),
        "fn c() {}"
    );
}

#[test]
fn something_at_the_original_place_is_never_overwritten() {
    let l = lab();
    let calls = Mutex::default();
    let item = l.ws.join("a.txt");
    let token = l
        .undo
        .trash("/workspace/a.txt", &l.ws, &item, &removing(&calls))
        .unwrap()
        .unwrap();
    std::fs::write(&item, "new").unwrap();
    assert_eq!(
        l.undo.restore(&token),
        Err(Failure::Exists("/workspace/a.txt".into()))
    );
    assert_eq!(std::fs::read_to_string(&item).unwrap(), "new");
    // The copy is kept: once the place is free the restore works.
    std::fs::remove_file(&item).unwrap();
    l.undo.restore(&token).unwrap();
    assert_eq!(std::fs::read_to_string(&item).unwrap(), "alpha");
}

#[test]
fn an_unknown_or_expired_token_is_expired() {
    let l = lab();
    assert_eq!(l.undo.restore("nope"), Err(Failure::Expired));
    let short = Undo::with_limits(l.undo.root.clone(), Duration::ZERO, UNDO_MAX_BYTES);
    let calls = Mutex::default();
    let item = l.ws.join("a.txt");
    let token = short
        .trash("/workspace/a.txt", &l.ws, &item, &removing(&calls))
        .unwrap()
        .unwrap();
    assert_eq!(short.restore(&token), Err(Failure::Expired));
    assert!(!short.root.join(&token).exists(), "the copy was swept");
    assert!(!item.exists());
}

#[test]
fn an_item_over_the_cap_is_trashed_with_no_token() {
    let l = lab();
    let small = Undo::with_limits(l.undo.root.clone(), UNDO_LIFE, 4);
    let calls = Mutex::default();
    let item = l.ws.join("a.txt");
    let r = small.trash("/workspace/a.txt", &l.ws, &item, &removing(&calls));
    assert_eq!(r, Ok(None));
    assert!(!item.exists() && calls.lock().unwrap().len() == 1);
}

#[test]
fn a_failed_trash_leaves_the_item_and_removes_the_copy() {
    let l = lab();
    let item = l.ws.join("a.txt");
    let refusing =
        |_: &Path| -> Result<(), Failure> { Err(Failure::Unsupported("no trash here".into())) };
    let r = l.undo.trash("/workspace/a.txt", &l.ws, &item, &refusing);
    assert_eq!(r, Err(Failure::Unsupported("no trash here".into())));
    assert!(item.exists(), "never deleted for good");
    let left = std::fs::read_dir(&l.undo.root).map_or(0, Iterator::count);
    assert_eq!(left, 0);
}

#[test]
fn leftovers_of_a_previous_run_are_cleared() {
    let l = lab();
    std::fs::create_dir_all(l.undo.root.join("old/x")).unwrap();
    l.undo.clear_leftovers();
    assert!(!l.undo.root.exists());
    l.undo.clear_leftovers(); // Nothing there is fine.
}

#[tokio::test]
async fn the_call_refuses_what_no_read_write_pre_open_holds() {
    let dir = tempfile::tempdir().unwrap();
    let (b, captured) = broker(vec![
        Preopen {
            host: dir.path().to_owned(),
            guest: "/workspace".into(),
            access: Access::ReadWrite,
        },
        Preopen {
            host: dir.path().join("ro"),
            guest: "/ro".into(),
            access: Access::Read,
        },
    ]);
    for guest in ["/workspace", "/ro/x.txt", "/etc/passwd", "/workspace/../x"] {
        let r = trash_guest(&b, guest.into()).await;
        assert!(matches!(r, Err(Failure::NotGranted(_))), "{guest}: {r:?}");
    }
    b.flush_files();
    let lines = captured.lines();
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|l| l.contains(r#""outcome":"refused""#)));
    assert_eq!(
        restore_token(&b, "nope".into()).await,
        Err(Failure::Expired)
    );
}
