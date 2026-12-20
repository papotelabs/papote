use super::*;
use crate::window_memory::{NormalRect, load, path_in};
use tauri::test::mock_app;

fn seen(maximized: bool, x: i32) -> Seen {
    Seen {
        maximized,
        normal: NormalRect::new(x, 100, 1000, 700),
    }
}

fn memory(maximized: bool, x: i32) -> WindowMemory {
    WindowMemory::after(None, seen(maximized, x))
}

#[test]
fn a_change_schedules_one_save_until_it_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    let keeper = Keeper::new(path.clone(), None);
    assert!(keeper.note(seen(false, 200)), "the first look is news");
    assert!(!keeper.note(seen(false, 210)), "a save is waiting already");
    assert!(!keeper.note(seen(false, 220)));
    assert_eq!(load(&path), (None, None), "nothing written before the save");

    keeper.flush().unwrap();
    assert_eq!(
        load(&path),
        (Some(memory(false, 220)), None),
        "the last look"
    );

    assert!(!keeper.note(seen(false, 220)), "as the file says: no news");
    assert!(keeper.note(seen(true, 220)), "maximised: news again");
    keeper.flush().unwrap();
    assert_eq!(load(&path), (Some(memory(true, 220)), None));
}

#[test]
fn a_window_as_the_file_says_is_never_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    let keeper = Keeper::new(path.clone(), Some(memory(true, 200)));
    // Nothing seen yet, then seen as it was read: the file, absent here, is not made.
    keeper.flush().unwrap();
    assert!(!keeper.note(seen(true, 200)));
    keeper.flush().unwrap();
    assert!(!path.exists());
    // A keeper that read nothing and saw nothing writes nothing either.
    Keeper::new(path.clone(), None).flush().unwrap();
    assert!(!path.exists());
}

#[test]
fn maximising_keeps_the_rectangle_to_go_back_to() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    let keeper = Keeper::new(path.clone(), Some(memory(false, 200)));
    // A look that tells the state only, as elsewhere than on Windows.
    let state_only = Seen {
        maximized: true,
        normal: None,
    };
    assert!(keeper.note(state_only));
    keeper.flush().unwrap();
    assert_eq!(load(&path), (Some(memory(true, 200)), None));
}

#[test]
fn a_failed_save_is_said_and_tried_again_by_the_next_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    // A folder where the file goes: the rename fails.
    std::fs::create_dir(&path).unwrap();
    let keeper = Keeper::new(path.clone(), None);
    assert!(keeper.note(seen(false, 200)));
    assert!(keeper.flush().is_err());
    std::fs::remove_dir(&path).unwrap();
    assert!(
        keeper.note(seen(false, 210)),
        "a save is scheduled again after a failed one"
    );
    keeper.flush().unwrap();
    assert_eq!(load(&path), (Some(memory(false, 210)), None));
}

#[test]
fn closing_and_exiting_save_what_is_known_and_need_no_window() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    let app = mock_app();
    // Without a keeper (a setup that failed before the window): nothing to do, no panic.
    changed(app.handle());
    closing(app.handle());
    exiting(app.handle());

    let keeper = Arc::new(Keeper::new(path.clone(), None));
    app.manage(keeper.clone());
    assert!(keeper.note(seen(false, 200)));
    exiting(app.handle());
    assert_eq!(load(&path), (Some(memory(false, 200)), None));

    assert!(keeper.note(seen(true, 200)));
    // No main window here: nothing new is seen, what was noted is saved.
    changed(app.handle());
    closing(app.handle());
    assert_eq!(load(&path), (Some(memory(true, 200)), None));
}
