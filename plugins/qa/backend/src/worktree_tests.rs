// Where a call's scenarios are, from the core's `_meta` alone. The calls through the server are in
// worktree_call_tests.rs.
use super::*;
use std::path::PathBuf;

struct Lab {
    _dir: tempfile::TempDir,
    ws: PathBuf,
}

impl Lab {
    fn new() -> Lab {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(ws.join(".papote/work/fix")).unwrap();
        Lab { _dir: dir, ws }
    }

    fn work(&self) -> PathBuf {
        self.ws.join(".papote/work")
    }

    fn meta(&self, working: &Path) -> Value {
        json!({
            "papote/workingFolder": working.display().to_string(),
            "papote/workspaceFolder": self.ws.display().to_string(),
        })
    }

    fn place(&self, meta: &Value) -> Result<Option<Worktree>, String> {
        worktree_of(meta, &self.work())
    }
}

#[test]
fn no_working_folder_or_the_workspace_folder_itself_is_the_main_checkout() {
    let lab = Lab::new();
    for meta in [
        json!({}),
        Value::Null,
        json!({ "papote/workingFolder": "" }),
        lab.meta(&lab.ws),
    ] {
        assert!(lab.place(&meta).unwrap().is_none(), "{meta}");
    }
}

#[test]
fn a_worktree_of_papote_keeps_its_scenarios_in_its_own_qa_folder() {
    let lab = Lab::new();
    let wt = lab
        .place(&lab.meta(&lab.ws.join(".papote/work/fix")))
        .unwrap()
        .expect("a worktree");
    assert_eq!(wt.rel, ".papote/work/fix");
    assert_eq!(
        wt.store.dir,
        lab.work().join("fix").join(".papote").join("qa")
    );
    assert_eq!(wt.store.shown_dir, ".papote/work/fix/.papote/qa");
    // Written with the other separator, as the core may display a Windows path.
    if cfg!(windows) {
        let slashed = lab
            .ws
            .join(".papote/work/fix")
            .display()
            .to_string()
            .replace('\\', "/");
        let meta = json!({ "papote/workingFolder": slashed, "papote/workspaceFolder": lab.ws.display().to_string() });
        assert_eq!(lab.place(&meta).unwrap().unwrap().rel, ".papote/work/fix");
    }
}

#[test]
fn any_other_folder_is_refused_and_never_taken_for_the_main_checkout() {
    let lab = Lab::new();
    std::fs::create_dir_all(lab.ws.join(".papote/work/fix/sub")).unwrap();
    std::fs::create_dir_all(lab.ws.join(".papote/other/fix")).unwrap();
    std::fs::write(lab.work().join("file"), "x").unwrap();
    let outside = lab.ws.parent().unwrap().join("elsewhere/.papote/work/fix");
    let cases = [
        (lab.meta(&outside), "is not inside the workspace folder"),
        (
            lab.meta(&lab.ws.join("src")),
            "is not one of Papote's worktrees",
        ),
        (lab.meta(&lab.work()), "is not one of Papote's worktrees"),
        (
            lab.meta(&lab.work().join("fix/sub")),
            "is not one of Papote's worktrees",
        ),
        (
            lab.meta(&lab.ws.join(".papote/other/fix")),
            "is not one of Papote's worktrees",
        ),
        (lab.meta(&lab.work().join("gone")), "cannot be reached"),
        (lab.meta(&lab.work().join("file")), "is not a folder"),
        (
            json!({ "papote/workingFolder": lab.work().join("fix").display().to_string() }),
            "does not say where the workspace folder is",
        ),
        (json!({ "papote/workingFolder": 3 }), "is not a path"),
        (
            json!({ "papote/workingFolder": "relative/.papote/work/fix", "papote/workspaceFolder": lab.ws.display().to_string() }),
            "is not an absolute path",
        ),
    ];
    for (meta, why) in cases {
        let refused = lab
            .place(&meta)
            .err()
            .unwrap_or_else(|| panic!("{meta} was taken"));
        assert!(refused.contains(why), "{meta}: {refused}");
        assert!(
            refused.contains("does not fall back to the main checkout"),
            "{refused}"
        );
    }
    let gone = lab
        .place(&lab.meta(&lab.work().join("gone")))
        .err()
        .unwrap();
    assert!(
        gone.contains("files.write:${workspace}/.papote/work"),
        "{gone}"
    );
}

#[test]
fn a_name_that_is_not_a_plain_folder_name_is_refused() {
    for name in ["", ".", "..", "a:b", "a\\b", "a/b", "a\u{7}"] {
        assert!(!plain(name), "{name:?}");
    }
    for name in ["fix", "fix-the-runner", "a b", "ü"] {
        assert!(plain(name), "{name:?}");
    }
}
