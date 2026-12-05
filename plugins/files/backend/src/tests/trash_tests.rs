//! `file.trash` and `file.restore` over a trash that records what it is asked.

use super::Ws;
use crate::trash::{RestoreError, Trash};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// A trash that answers what the test set and keeps what it was asked. Clones share both.
#[derive(Clone)]
struct FakeTrash {
    trashed: Rc<RefCell<Vec<String>>>,
    restored: Rc<RefCell<Vec<String>>>,
    trash_answer: Rc<RefCell<Result<Option<String>, String>>>,
    restore_answer: Rc<RefCell<Result<(), RestoreError>>>,
}

impl FakeTrash {
    fn new() -> FakeTrash {
        FakeTrash {
            trashed: Rc::default(),
            restored: Rc::default(),
            trash_answer: Rc::new(RefCell::new(Ok(Some("tok1".into())))),
            restore_answer: Rc::new(RefCell::new(Ok(()))),
        }
    }
}

impl Trash for FakeTrash {
    fn trash(&mut self, guest: &str) -> Result<Option<String>, String> {
        self.trashed.borrow_mut().push(guest.to_owned());
        self.trash_answer.borrow().clone()
    }

    fn restore(&mut self, token: &str) -> Result<(), RestoreError> {
        self.restored.borrow_mut().push(token.to_owned());
        self.restore_answer.borrow().clone()
    }
}

/// A workspace with a file and a folder, on a fake trash.
fn lab(name: &str) -> (Ws, FakeTrash) {
    let mut ws = Ws::new(name, &[("a.txt", b"a"), ("src/m.rs", b"m"), (".git/config", b"c")]);
    let fake = FakeTrash::new();
    ws.server.plugin.trash = Box::new(fake.clone());
    (ws, fake)
}

#[test]
fn a_file_and_a_folder_go_to_the_trash_with_a_token() {
    let (mut ws, fake) = lab("trash-ok");
    let answer = ws.handler("file.trash", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(answer, json!({ "path": "a.txt", "dir": false, "token": "tok1" }));
    *fake.trash_answer.borrow_mut() = Ok(Some("tok2".into()));
    let answer = ws.handler("file.trash", json!({ "path": "src" })).unwrap();
    assert_eq!(answer, json!({ "path": "src", "dir": true, "token": "tok2" }));
    // The host is given the path as the component sees it: the workspace folder, then the entry.
    let root = ws.root.to_string_lossy().replace('\\', "/");
    assert_eq!(*fake.trashed.borrow(), [format!("{root}/a.txt"), format!("{root}/src")]);
}

#[test]
fn no_undo_copy_is_a_null_token() {
    let (mut ws, fake) = lab("trash-big");
    *fake.trash_answer.borrow_mut() = Ok(None);
    let answer = ws.handler("file.trash", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(answer, json!({ "path": "a.txt", "dir": false, "token": Value::Null }));
    assert!(
        ws.handler("file.restore", json!({ "token": "tok1" }))
            .unwrap_err()
            .contains("can no longer be undone")
    );
}

#[test]
fn what_is_not_to_be_deleted_is_refused_before_the_host_is_asked() {
    let (mut ws, fake) = lab("trash-refused");
    assert!(ws.handler("file.trash", json!({ "path": "" })).unwrap_err().contains("workspace folder"));
    assert!(ws.handler("file.trash", json!({ "path": "." })).unwrap_err().contains("workspace folder"));
    assert!(ws.handler("file.trash", json!({ "path": ".git/config" })).unwrap_err().contains(".git"));
    assert!(ws.handler("file.trash", json!({ "path": ".git" })).unwrap_err().contains(".git"));
    assert!(ws.handler("file.trash", json!({ "path": "gone.txt" })).unwrap_err().contains("not found"));
    assert!(
        ws.handler("file.trash", json!({ "path": "../out.txt" }))
            .unwrap_err()
            .contains("outside the workspace")
    );
    assert!(ws.handler("file.trash", json!({})).is_err());
    assert!(fake.trashed.borrow().is_empty());
}

#[test]
fn a_refusal_of_the_host_is_the_answer_and_nothing_is_remembered() {
    let (mut ws, fake) = lab("trash-host-refuses");
    *fake.trash_answer.borrow_mut() = Err("this drive has no trash: nothing was deleted".into());
    let why = ws.handler("file.trash", json!({ "path": "a.txt" })).unwrap_err();
    assert_eq!(why, "this drive has no trash: nothing was deleted");
    assert!(ws.path("a.txt").exists());
    assert!(ws.handler("file.restore", json!({ "token": "tok1" })).is_err());
    assert!(fake.restored.borrow().is_empty(), "no token was kept");
}

#[test]
fn a_delete_is_undone_once_and_tells_the_shell_names_changed() {
    let (mut ws, fake) = lab("trash-restore");
    ws.handler("file.trash", json!({ "path": "src" })).unwrap();
    assert_eq!(ws.notes().len(), 1, "linksChanged after the delete");
    let answer = ws.handler("file.restore", json!({ "token": "tok1" })).unwrap();
    assert_eq!(answer, json!({ "path": "src", "dir": true }));
    assert_eq!(*fake.restored.borrow(), ["tok1"]);
    // The token is spent.
    let again = ws.handler("file.restore", json!({ "token": "tok1" })).unwrap_err();
    assert_eq!(again, "that delete can no longer be undone");
    assert_eq!(fake.restored.borrow().len(), 1);
}

#[test]
fn a_restore_over_an_entry_says_so_and_keeps_the_token() {
    let (mut ws, fake) = lab("trash-exists");
    ws.handler("file.trash", json!({ "path": "a.txt" })).unwrap();
    *fake.restore_answer.borrow_mut() = Err(RestoreError::Exists);
    let why = ws.handler("file.restore", json!({ "token": "tok1" })).unwrap_err();
    assert_eq!(why, "a.txt exists again: nothing was restored");
    *fake.restore_answer.borrow_mut() = Ok(());
    assert_eq!(ws.handler("file.restore", json!({ "token": "tok1" })).unwrap()["path"], "a.txt");
}

#[test]
fn an_unknown_or_expired_token_cannot_be_undone() {
    let (mut ws, fake) = lab("trash-expired");
    let unknown = ws.handler("file.restore", json!({ "token": "nope" })).unwrap_err();
    assert_eq!(unknown, "that delete can no longer be undone");
    assert!(fake.restored.borrow().is_empty(), "the host is not asked for a token Files never gave");
    ws.handler("file.trash", json!({ "path": "a.txt" })).unwrap();
    *fake.restore_answer.borrow_mut() = Err(RestoreError::Gone);
    let expired = ws.handler("file.restore", json!({ "token": "tok1" })).unwrap_err();
    assert_eq!(expired, "that delete can no longer be undone");
    assert!(ws.handler("file.restore", json!({})).is_err());
}

#[test]
fn without_a_trash_nothing_is_deleted() {
    let mut ws = Ws::new("trash-none", &[("a.txt", b"a")]);
    let why = ws.handler("file.trash", json!({ "path": "a.txt" })).unwrap_err();
    assert!(why.contains("nothing was deleted"), "{why}");
    assert!(ws.path("a.txt").exists());
}
