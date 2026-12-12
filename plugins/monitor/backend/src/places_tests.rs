use super::*;
use std::fs;

fn cmd(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

fn bases(root: &Path) -> Bases {
    Bases {
        data: Some(root.join("Roaming")),
        local: Some(root.join("Local")),
        home: Some(root.join("home")),
        macos: false,
    }
}

#[test]
fn reads_data_dir_from_the_command_line() {
    let c = cmd(&[
        "papote-server",
        "--port",
        "0",
        "--data-dir",
        "D:/data",
        "--exit-on-stdin-close",
    ]);
    assert_eq!(data_dir_arg(&c), Some(PathBuf::from("D:/data")));
    assert_eq!(
        data_dir_arg(&cmd(&["s", "--data-dir=E:/x"])),
        Some(PathBuf::from("E:/x"))
    );
    assert_eq!(data_dir_arg(&cmd(&["s", "--data-dir"])), None, "no value");
    assert_eq!(
        data_dir_arg(&cmd(&["--data-dir", "x"])),
        None,
        "the program is skipped"
    );
    assert_eq!(
        data_dir_arg(&cmd(&["s", "--data-dir", "a", "--data-dir", "b"])),
        Some(PathBuf::from("b")),
        "the last wins, as in the server"
    );
}

#[test]
fn a_relative_data_dir_is_the_servers_and_without_one_the_apps() {
    let b = bases(Path::new("/u"));
    let cwd = Path::new("/srv");
    let (dir, from) = data_folder(&cmd(&["s", "--data-dir", "data"]), Some(cwd), &b).unwrap();
    assert_eq!((dir, from), (cwd.join("data"), Source::CommandLine));
    let (dir, from) = data_folder(&[], None, &b).unwrap();
    assert_eq!(
        (dir, from),
        (Path::new("/u/Roaming").join(APP_ID), Source::Default)
    );
    assert_eq!(data_folder(&[], None, &Bases::default()), None);
}

#[test]
fn the_log_folder_is_the_apps_own_or_its_dev_one() {
    let root = Path::new("/u");
    let b = bases(root);
    let app = root.join("Roaming").join(APP_ID);
    let logs = root.join("Local").join(APP_ID).join("logs");
    assert_eq!(b.log_folder(&app), Some(logs.clone()));
    assert_eq!(b.log_folder(&app.join("dev")), Some(logs.join("dev")));
    assert_eq!(b.log_folder(&root.join("target/papote-dev-data")), None);
    let mac = Bases { macos: true, ..b };
    assert_eq!(
        mac.log_folder(&app),
        Some(root.join("home/Library/Logs").join(APP_ID))
    );
}

#[test]
fn finds_the_workspace_of_a_folder_seen_in_it() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("proj");
    let tree = ws.join(".papote/work/feat-x/src");
    fs::create_dir_all(&tree).unwrap();
    assert_eq!(
        workspace_root(&ws.join(".papote/work/feat-x")),
        Some(ws.clone())
    );
    assert_eq!(
        workspace_root(&tree),
        Some(ws.clone()),
        "deep in a worktree"
    );
    fs::create_dir_all(ws.join("shell/src")).unwrap();
    assert_eq!(
        workspace_root(&ws.join("shell/src")),
        Some(ws.clone()),
        "a sub-folder"
    );
    assert_eq!(workspace_root(&ws), Some(ws.clone()));

    let bare = tmp.path().join("bare");
    fs::create_dir_all(bare.join(".papote/wiki")).unwrap();
    assert_eq!(workspace_root(&bare), None, "nothing to measure there");
    fs::create_dir_all(bare.join(".papote/mockups")).unwrap();
    assert_eq!(workspace_root(&bare), Some(bare));
    assert_eq!(workspace_root(&tmp.path().join("nowhere")), None);
}

#[test]
fn same_path_ignores_case_where_the_os_does() {
    assert!(same_path(Path::new("a/b"), Path::new("a/./b/")));
    assert_eq!(
        same_path(Path::new("A/B"), Path::new("a/b")),
        cfg!(any(windows, target_os = "macos"))
    );
}
