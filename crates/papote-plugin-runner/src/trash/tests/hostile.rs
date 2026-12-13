//! A hostile plugin's trash calls: paths that climb out, name a device or a stream, go through
//! or are links; trees huge or deep; tokens made up; restores into a place that changed. Each is
//! refused or done inside the pre-open, and nothing is deleted for good.

use std::sync::atomic::AtomicUsize;

use super::*;
use crate::broker::tests::broker_in;

/// A mover that records the call and leaves the item where it is.
fn recording(calls: &Mutex<Vec<PathBuf>>) -> impl Fn(&Path) -> Result<(), Failure> + '_ {
    move |p| {
        calls.lock().unwrap().push(p.to_owned());
        Ok(())
    }
}

/// Makes a link to a folder, or `None` when this machine gives no right to.
fn dir_link(target: &Path, link: &Path) -> Option<()> {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.ok()
}

fn file_link(target: &Path, link: &Path) -> Option<()> {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.ok()
}

#[test]
fn device_names_and_streams_are_never_handed_to_the_trash() {
    let l = lab();
    let calls = Mutex::default();
    for name in [
        "CON",
        "NUL",
        "nul",
        "aux.txt",
        "COM1",
        "LPT1",
        "con.txt",
        "a.txt:secret",
        "a.txt::$DATA",
    ] {
        let r = l.undo.trash(
            &format!("/workspace/{name}"),
            &l.ws,
            &l.ws.join(name),
            &recording(&calls),
        );
        assert!(r.is_err(), "{name}: {r:?}");
    }
    assert!(calls.lock().unwrap().is_empty(), "{:?}", calls.lock());
    assert_eq!(
        std::fs::read_to_string(l.ws.join("a.txt")).unwrap(),
        "alpha"
    );
}

#[test]
fn a_link_as_the_item_is_trashed_itself_with_no_copy_of_what_it_points_at() {
    let l = lab();
    let outside = l.ws.parent().unwrap().join("secret.txt");
    std::fs::write(&outside, "secret").unwrap();
    let link = l.ws.join("ln.txt");
    if file_link(&outside, &link).is_none() {
        return; // No right to make links here: nothing to check.
    }
    let calls = Mutex::default();
    let r = l
        .undo
        .trash("/workspace/ln.txt", &l.ws, &link, &recording(&calls));
    assert_eq!(r, Ok(None), "a link is not copied for an undo");
    assert_eq!(calls.lock().unwrap().as_slice(), [link]);
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "secret");
}

#[test]
fn a_folder_holding_a_link_gets_no_undo_copy_so_nothing_outside_is_copied() {
    let l = lab();
    let outside = l.ws.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("big.bin"), "outside").unwrap();
    if dir_link(&outside, &l.ws.join("src/out")).is_none() {
        return;
    }
    let calls = Mutex::default();
    let r = l.undo.trash(
        "/workspace/src",
        &l.ws,
        &l.ws.join("src"),
        &recording(&calls),
    );
    assert_eq!(r, Ok(None));
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert!(
        std::fs::read_dir(&l.undo.root).map_or(0, Iterator::count) == 0,
        "no copy was made"
    );
}

#[test]
fn a_restore_through_a_folder_that_became_a_link_is_refused() {
    let l = lab();
    let calls = Mutex::default();
    let item = l.ws.join("src/deep/c.rs");
    let token = l
        .undo
        .trash("/workspace/src/deep/c.rs", &l.ws, &item, &removing(&calls))
        .unwrap()
        .unwrap();
    let outside = l.ws.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::remove_dir_all(l.ws.join("src")).unwrap();
    if dir_link(&outside, &l.ws.join("src")).is_none() {
        return;
    }
    let r = l.undo.restore(&token);
    assert!(matches!(r, Err(Failure::NotGranted(_))), "{r:?}");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn a_restore_under_a_file_that_took_a_folders_place_is_not_found() {
    let l = lab();
    let calls = Mutex::default();
    let item = l.ws.join("src/deep/c.rs");
    let token = l
        .undo
        .trash("/workspace/src/deep/c.rs", &l.ws, &item, &removing(&calls))
        .unwrap()
        .unwrap();
    std::fs::remove_dir_all(l.ws.join("src")).unwrap();
    std::fs::write(l.ws.join("src"), "a file now").unwrap();
    assert!(matches!(l.undo.restore(&token), Err(Failure::NotFound(_))));
    assert_eq!(
        std::fs::read_to_string(l.ws.join("src")).unwrap(),
        "a file now"
    );
}

#[test]
fn made_up_tokens_are_expired() {
    let l = lab();
    for token in [
        "",
        "..",
        "../../etc",
        "/",
        "\\",
        "0".repeat(32).as_str(),
        "x".repeat(10_000).as_str(),
    ] {
        assert_eq!(l.undo.restore(token), Err(Failure::Expired), "{token}");
        assert_eq!(l.undo.place(token), None);
    }
}

#[test]
fn a_tree_over_the_cap_is_measured_no_further_and_trashed_without_a_copy() {
    let l = lab();
    let big = l.ws.join("big");
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..200 {
        std::fs::write(big.join(format!("{i}.bin")), [0u8; 64]).unwrap();
    }
    let capped = Undo::with_limits(l.undo.root.clone(), UNDO_LIFE, 1000);
    let calls = Mutex::default();
    let r = capped.trash("/workspace/big", &l.ws, &big, &recording(&calls));
    assert_eq!(r, Ok(None));
    assert_eq!(tree::measure(&big, 1000), None);
    assert_eq!(tree::measure(&big, u64::MAX), Some(200 * 64));
}

#[test]
fn a_deep_and_wide_tree_comes_back_whole() {
    let l = lab();
    let top = l.ws.join("deep");
    let mut at = top.clone();
    for i in 0..60 {
        at.push(format!("d{i}"));
    }
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("leaf.txt"), "leaf").unwrap();
    for i in 0..300 {
        std::fs::write(top.join(format!("f{i}")), format!("{i}")).unwrap();
    }
    let calls = Mutex::default();
    let token = l
        .undo
        .trash("/workspace/deep", &l.ws, &top, &removing(&calls))
        .unwrap()
        .expect("a copy");
    assert!(!top.exists());
    l.undo.restore(&token).unwrap();
    assert_eq!(
        std::fs::read_to_string(at.join("leaf.txt")).unwrap(),
        "leaf"
    );
    assert_eq!(std::fs::read_dir(&top).unwrap().count(), 301);
}

#[test]
fn a_move_places_the_tree_anew_then_removes_it_and_never_leaves_half_a_copy() {
    let l = lab();
    let to = l.ws.parent().unwrap().join("moved");
    tree::move_tree(&l.ws.join("src"), &to).unwrap();
    assert!(!l.ws.join("src").exists());
    assert_eq!(
        std::fs::read_to_string(to.join("deep/c.rs")).unwrap(),
        "fn c() {}"
    );
    tree::move_tree(&l.ws.join("a.txt"), &to.join("a.txt")).unwrap();
    assert!(!l.ws.join("a.txt").exists());

    // A source that cannot be copied whole: the part copied is removed.
    let half = l.ws.parent().unwrap().join("half");
    let src = l.ws.join("mixed");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a"), "a").unwrap();
    if file_link(&to.join("a.txt"), &src.join("z-link")).is_none() {
        return;
    }
    assert!(tree::move_tree(&src, &half).is_err());
    assert!(!half.exists(), "no half copy");
    assert!(src.join("a").exists(), "the source stays");
    assert!(tree::move_tree(&l.ws.join("none"), &half).is_err());
}

#[test]
fn network_shares_are_refused_before_the_trash_is_called() {
    for unc in [r"\\server\share\x.txt", r"\\?\UNC\server\share\x.txt"] {
        let path = Path::new(unc);
        assert_eq!(system::on_network_share(path), cfg!(windows), "{unc}");
        if cfg!(windows) {
            assert!(matches!(
                system::system_trash(path),
                Err(Failure::Unsupported(_))
            ));
        }
    }
    assert!(!system::on_network_share(Path::new("C:/work/x")));
    assert!(!system::on_network_share(Path::new("relative/x")));
    // The folder of a test is on a local drive.
    let local = tempfile::tempdir().unwrap();
    assert!(!system::on_network_share(local.path()));
}

/// A drive letter mapped to a share (`Z:` over `\\server\share`) is a share too: the path
/// holds no UNC prefix, so the drive's type is asked.
#[test]
fn a_drive_mapped_to_a_share_is_a_share() {
    let mapped_z = |letter: u8| letter.eq_ignore_ascii_case(&b'Z');
    for path in [r"Z:\work\x.txt", r"\\?\Z:\work\x.txt"] {
        assert_eq!(
            system::on_share_with(Path::new(path), mapped_z),
            cfg!(windows),
            "{path}"
        );
    }
    assert!(!system::on_share_with(
        Path::new(r"C:\work\x.txt"),
        mapped_z
    ));
}

#[test]
fn the_trash_crates_errors_are_sorted() {
    let l = lab();
    let error = |text: &str| ::trash::Error::Unknown {
        description: text.to_owned(),
    };
    assert!(matches!(
        system::trash_failure(&error("whatever"), &l.ws.join("gone")),
        Failure::NotFound(_)
    ));
    let here = l.ws.join("a.txt");
    assert!(matches!(
        system::trash_failure(&error("Operation NOT SUPPORTED here"), &here),
        Failure::Unsupported(_)
    ));
    assert!(matches!(
        system::trash_failure(&error("access denied"), &here),
        Failure::Failed(_)
    ));
}

#[test]
fn every_failure_reads_as_a_line() {
    for (f, line) in [
        (Failure::NotGranted("a".into()), "a"),
        (Failure::NotFound("b".into()), "b"),
        (Failure::Unsupported("c".into()), "c"),
        (Failure::Exists("d".into()), "d"),
        (Failure::Failed("e".into()), "e"),
        (Failure::Expired, "the undo copy is gone"),
    ] {
        assert_eq!(calls::describe(&f), line);
    }
}

static MOVES: AtomicUsize = AtomicUsize::new(0);

fn counting_remove(p: &Path) -> Result<(), Failure> {
    MOVES.fetch_add(1, Ordering::SeqCst);
    std::fs::remove_file(p).map_err(|e| Failure::Failed(e.to_string()))
}

fn failing(_: &Path) -> Result<(), Failure> {
    Err(Failure::Failed("the bin is full".into()))
}

#[tokio::test]
async fn the_calls_climb_nowhere_and_report_each_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("a.txt"), "alpha").unwrap();
    std::fs::write(dir.path().join("outside.txt"), "o").unwrap();
    let (b, captured) = broker_in(
        vec![Preopen {
            host: ws.clone(),
            guest: "/workspace".into(),
            access: Access::ReadWrite,
        }],
        dir.path().join("app"),
    );
    // A drive inside the path climbs out only on Windows: elsewhere `C:` is a folder's name.
    let windows_only: &[&str] = if cfg!(windows) {
        &["/workspace/C:/Windows/win.ini"]
    } else {
        &[]
    };
    for &guest in [
        "/workspace/../outside.txt",
        "/workspace/./a.txt",
        "/workspace/a/../../outside.txt",
        "/workspace\\..\\outside.txt",
        "/workspacex/a.txt",
        "workspace/a.txt",
        "",
    ]
    .iter()
    .chain(windows_only)
    {
        let r = calls::trash_with(&b, guest.into(), counting_remove).await;
        assert!(matches!(r, Err(Failure::NotGranted(_))), "{guest}: {r:?}");
    }
    assert_eq!(MOVES.load(Ordering::SeqCst), 0);
    assert!(dir.path().join("outside.txt").exists());

    let r = calls::trash_with(&b, "/workspace/a.txt".into(), failing).await;
    assert_eq!(r, Err(Failure::Failed("the bin is full".into())));
    let token = calls::trash_with(&b, "/workspace//a.txt".into(), counting_remove)
        .await
        .unwrap()
        .expect("a copy");
    assert!(!ws.join("a.txt").exists());
    restore_token(&b, token.clone()).await.unwrap();
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "alpha");
    assert_eq!(restore_token(&b, token).await, Err(Failure::Expired));

    b.flush_files();
    let lines = captured.lines().join("\n");
    for outcome in ["refused", "failed", "allowed"] {
        assert!(
            lines.contains(&format!(r#""outcome":"{outcome}""#)),
            "{outcome}: {lines}"
        );
    }
}
