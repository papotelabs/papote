//! What bounds the trash's work: a tree's depth, what is at the original place on restore, the
//! space the undo copies take, and a call whose time ran out.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use super::*;
use crate::broker::tests::broker_in;

/// A tree a plugin can make in `/data` (size 0, so under every cap) far deeper than a stack of
/// recursive calls holds: the copy walks it with a list. Run on a small stack, where one frame
/// per level would overflow and abort the process.
#[test]
fn a_very_deep_tree_is_copied_without_recursion() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().join("deep");
    let mut at = top.clone();
    std::fs::create_dir(&at).unwrap();
    for _ in 0..1000 {
        at.push("d");
        std::fs::create_dir(&at).unwrap();
    }
    std::fs::write(at.join("leaf.txt"), "leaf").unwrap();
    let copy = dir.path().join("copy");
    let (from, to) = (top.clone(), copy.clone());
    let copied = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(move || tree::copy_tree(&from, &to).map_err(|e| e.to_string()))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(copied, Ok(()));
    let leaf = copy.join(at.strip_prefix(&top).unwrap()).join("leaf.txt");
    assert_eq!(std::fs::read_to_string(leaf).unwrap(), "leaf");
}

/// What appears at the original place between the restore's check and its move (the person's
/// editor saving) is never replaced nor removed: the move fails as `exists`.
#[test]
fn a_restore_never_replaces_what_came_to_the_original_place() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("copy.txt");
    let original = dir.path().join("a.txt");
    std::fs::write(&copy, "the undo copy").unwrap();
    std::fs::write(&original, "saved meanwhile").unwrap();
    let moved = tree::move_tree(&copy, &original);
    assert_eq!(
        moved.map_err(|e| e.kind()),
        Err(io::ErrorKind::AlreadyExists)
    );
    assert_eq!(
        std::fs::read_to_string(&original).unwrap(),
        "saved meanwhile"
    );
    assert!(copy.exists(), "the copy is kept for a later restore");

    // A folder, onto a folder (empty: a rename would replace it on Unix) or onto a file.
    let folder = dir.path().join("copy-dir");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    std::fs::write(folder.join("sub/x.txt"), "x").unwrap();
    let empty = dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert!(tree::move_tree(&folder, &empty).is_err());
    assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
    assert!(tree::move_tree(&folder, &original).is_err());
    assert_eq!(
        std::fs::read_to_string(&original).unwrap(),
        "saved meanwhile"
    );
    assert!(folder.join("sub/x.txt").exists());

    // Where the place is free, the folder moves whole.
    let place = dir.path().join("restored");
    tree::move_tree(&folder, &place).unwrap();
    assert!(!folder.exists());
    assert_eq!(
        std::fs::read_to_string(place.join("sub/x.txt")).unwrap(),
        "x"
    );
}

/// The copies of one runner hold at most `total_bytes` together: the oldest go first.
#[test]
fn the_undo_copies_have_a_total_and_the_oldest_go_first() {
    let l = lab();
    let undo = Undo {
        total_bytes: 10,
        ..Undo::new(l.undo.root.clone())
    };
    let calls = Mutex::new(Vec::new());
    let mut tokens = Vec::new();
    for name in ["one.txt", "two.txt", "six.txt"] {
        let item = l.ws.join(name);
        std::fs::write(&item, "four").unwrap();
        let token = undo
            .trash(
                &format!("/workspace/{name}"),
                &l.ws,
                &item,
                &removing(&calls),
            )
            .unwrap()
            .expect("a copy");
        tokens.push(token);
    }
    assert_eq!(undo.restore(&tokens[0]), Err(Failure::Expired), "dropped");
    assert_eq!(std::fs::read_dir(&undo.root).unwrap().count(), 2);
    undo.restore(&tokens[1]).unwrap();
    undo.restore(&tokens[2]).unwrap();
    assert!(l.ws.join("six.txt").exists());
}

static MOVES: AtomicUsize = AtomicUsize::new(0);

fn counting_remove(p: &Path) -> Result<(), Failure> {
    MOVES.fetch_add(1, Ordering::SeqCst);
    std::fs::remove_file(p).map_err(|e| Failure::Failed(e.to_string()))
}

/// A trash call whose time runs out while its work waits (here, on the undo list, held by
/// the test) stops before the move: the item stays, rather than going to the trash with a
/// token the plugin never receives.
#[tokio::test]
async fn a_call_cut_off_before_the_move_trashes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("a.txt"), "alpha").unwrap();
    let (b, _) = broker_in(
        vec![Preopen {
            host: ws.clone(),
            guest: "/workspace".into(),
            access: Access::ReadWrite,
        }],
        dir.path().join("app"),
    );
    let (release, held) = std::sync::mpsc::channel::<()>();
    let (locked, is_locked) = std::sync::mpsc::channel::<()>();
    let holder = Arc::clone(&b);
    let holding = std::thread::spawn(move || {
        let _items = holder.undo.items();
        let _ = locked.send(());
        let _ = held.recv();
    });
    is_locked.recv().unwrap();
    let call = calls::trash_with(&b, "/workspace/a.txt".into(), counting_remove);
    let cut = tokio::time::timeout(std::time::Duration::from_millis(100), call).await;
    assert!(cut.is_err(), "the call should still be waiting");
    release.send(()).unwrap();
    holding.join().unwrap();
    // The work, off the async threads, goes on to its end.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(
        MOVES.load(Ordering::SeqCst),
        0,
        "moved after its call ended"
    );
    assert!(ws.join("a.txt").exists());
}
