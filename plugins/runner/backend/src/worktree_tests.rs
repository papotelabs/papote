use super::*;
use crate::testing::{Desk, FakeCore, temp_dir};

fn inside(rel: &str) -> Result<Place, String> {
    Ok(Place::Inside(rel.to_owned()))
}

#[test]
fn a_windows_working_folder_is_placed_ignoring_case_and_separators() {
    let ws = r"C:\projects\papote";
    assert_eq!(place(ws, r"C:\projects\papote\.papote\work\fix-login"), inside(".papote/work/fix-login"));
    assert_eq!(place(ws, r"c:\Projects\PAPOTE\.papote\work\fix-login\"), inside(".papote/work/fix-login"));
    assert_eq!(place(ws, "C:/projects/papote/.papote/work/fix-login"), inside(".papote/work/fix-login"));
    assert_eq!(place(ws, r"\\?\C:\projects\papote\.papote\work\x"), inside(".papote/work/x"));
    assert_eq!(place(r"C:\projects\papote\", r"C:\projects\papote\.\sub"), inside("sub"));
    // The workspace folder itself, however written, runs the script as written.
    for same in [r"C:\projects\papote", r"c:\projects\papote\", "C:/Projects/Papote"] {
        assert_eq!(place(ws, same), Ok(Place::Workspace), "{same}");
    }
    let unc = r"\\server\share\ws";
    assert_eq!(place(unc, r"\\server\share\ws\.papote\work\a"), inside(".papote/work/a"));
    assert_eq!(place(unc, r"\\?\UNC\server\share\ws\.papote\work\a"), inside(".papote/work/a"));
}

#[test]
fn a_folder_outside_the_workspace_or_with_dots_is_refused() {
    let ws = r"C:\projects\papote";
    for out in [
        r"C:\projects",
        r"C:\projects\papote-other\x",
        r"D:\projects\papote\x",
        r"\\server\share\projects\papote\x",
        "projects/papote/x",
        r"C:projects\papote\x",
        "",
    ] {
        assert!(place(ws, out).is_err(), "{out}");
    }
    let dots = place(ws, r"C:\projects\papote\.papote\work\..\..\..\elsewhere").unwrap_err();
    assert!(dots.contains(".."), "{dots}");
    assert!(place(ws, r"C:\projects\papote\x\..\y").is_err());
    // A name a run's folder cannot hold: a stream's colon.
    assert!(place(ws, r"C:\projects\papote\x:y").is_err());
    assert!(place("relative", r"C:\x").is_err());
}

#[test]
fn a_posix_working_folder_keeps_case_and_backslashes() {
    let ws = "/home/me/papote";
    assert_eq!(place(ws, "/home/me/papote/.papote/work/a/"), inside(".papote/work/a"));
    assert_eq!(place(ws, "/home/me/papote"), Ok(Place::Workspace));
    assert!(place(ws, "/home/me/Papote/.papote/work/a").is_err(), "case counts");
    assert!(place(ws, "/home/me/papote2").is_err());
    assert!(place(ws, r"C:\home\me\papote\a").is_err(), "another kind of path");
    assert!(place(ws, "/home/me/papote/../x").is_err());
}

#[test]
fn the_run_folder_is_the_scripts_inside_the_working_folder() {
    assert_eq!(run_cwd(".papote/work/a", None).unwrap(), ".papote/work/a");
    assert_eq!(run_cwd(".papote/work/a", Some("shell")).unwrap(), ".papote/work/a/shell");
    assert_eq!(run_cwd(".papote/work/a", Some(r"web\app")).unwrap(), r".papote/work/a/web\app");
    assert!(run_cwd(&"x".repeat(MAX_CWD_BYTES), Some("y")).is_err());
}

#[test]
fn a_run_name_says_its_script_and_folder_and_stays_within_sixty_characters() {
    assert_eq!(run_name("preview", ".papote/work/fix-login"), "preview@fix-login");
    assert_eq!(run_name("preview", ".Papote/Work/fix-login"), "preview@fix-login");
    // Two folders of one name elsewhere differ by a hash of the whole folder.
    let a = run_name("dev", "trees/a/x");
    let b = run_name("dev", "trees/b/x");
    assert!(a.starts_with("dev@x~") && b.starts_with("dev@x~"), "{a} {b}");
    assert_ne!(a, b);
    assert_eq!(run_name("dev", "x"), format!("dev@x~{}", short_hash("x", 6)));
    // A long one is cut and ended by a hash, the same each time.
    let long = run_name("worktree-preview", ".papote/work/build-a-worktree-preview-a-way-for-an-agent-to-run");
    assert_eq!(long.chars().count(), MAX_NAME_CHARS);
    assert!(long.starts_with("worktree-preview@build-a-worktree"), "{long}");
    assert_eq!(long, run_name("worktree-preview", ".papote/work/build-a-worktree-preview-a-way-for-an-agent-to-run"));
    assert_ne!(long, run_name("worktree-preview", ".papote/work/build-a-worktree-preview-a-way-for-an-agent-to-rux"));
    let wide = run_name(&"é".repeat(60), ".papote/work/a");
    assert_eq!(wide.chars().count(), MAX_NAME_CHARS);
}

#[test]
fn the_names_outlive_the_component() {
    let dir = temp_dir("worktrees");
    let mut w = Worktrees::new(&dir);
    w.remember("dev@a", "dev", ".papote/work/a", 1).unwrap();
    let mut again = Worktrees::new(&dir);
    let mut run = json!({ "id": "x_1", "script": "DEV@A", "state": "running" });
    again.label(&mut run);
    assert_eq!(run, json!({ "id": "x_1", "script": "dev", "worktree": ".papote/work/a", "runName": "DEV@A", "state": "running" }));
    // Labelled once: a record already labelled is left as it is.
    let before = run.clone();
    again.label(&mut run);
    assert_eq!(run, before);
    let mut plain = json!({ "id": "x_2", "script": "dev" });
    again.label(&mut plain);
    assert_eq!(plain, json!({ "id": "x_2", "script": "dev" }));
}

#[test]
fn past_the_names_kept_the_least_recent_goes() {
    let dir = temp_dir("worktrees-kept");
    let mut w = Worktrees::new(&dir);
    for i in 0..=KEPT as u64 {
        w.remember(&format!("dev@{i}"), "dev", &format!(".papote/work/{i}"), 100 + i).unwrap();
    }
    let mut first = json!({ "script": "dev@0" });
    w.label(&mut first);
    assert!(first.get("worktree").is_none());
    let mut last = json!({ "script": format!("dev@{KEPT}") });
    w.label(&mut last);
    assert_eq!(last["script"], "dev");
}

#[test]
fn the_core_answers_are_labelled_only_where_they_hold_runs() {
    let dir = temp_dir("labelling");
    let desk = Rc::new(RefCell::new(Desk::default()));
    let worktrees = Rc::new(RefCell::new(Worktrees::new(&dir)));
    let mut core = Labelling { inner: Box::new(FakeCore(desk.clone())), worktrees: worktrees.clone() };
    let run = json!({ "id": "x_1", "script": "dev@a", "state": "running" });
    let answers = [Ok(json!({ "runs": [run.clone(), { "id": "x_2", "script": "dev" }] })), Ok(json!({ "run": run.clone(), "chunks": [] })), Ok(run.clone())];
    // Nothing noted: the answer is passed as it came.
    desk.borrow_mut().answers.extend(answers.clone());
    assert_eq!(core.request("run.list", "{}").unwrap(), answers[0].clone().unwrap().to_string());
    desk.borrow_mut().answers.clear();
    worktrees.borrow_mut().remember("dev@a", "dev", ".papote/work/a", 1).unwrap();
    desk.borrow_mut().answers.extend(answers);
    let list: Value = serde_json::from_str(&core.request("run.list", "{}").unwrap()).unwrap();
    assert_eq!((list["runs"][0]["script"].as_str(), list["runs"][0]["worktree"].as_str()), (Some("dev"), Some(".papote/work/a")));
    assert!(list["runs"][1].get("worktree").is_none());
    let read: Value = serde_json::from_str(&core.request("run.read", "{}").unwrap()).unwrap();
    assert_eq!(read["run"]["runName"], "dev@a");
    let started: Value = serde_json::from_str(&core.request("run.start", "{}").unwrap()).unwrap();
    assert_eq!(started["worktree"], ".papote/work/a");
    desk.borrow_mut().answers.push_back(Ok(json!({ "script": "dev@a" })));
    let forgot: Value = serde_json::from_str(&core.request("run.forget", "{}").unwrap()).unwrap();
    assert_eq!(forgot, json!({ "script": "dev@a" }));
}
