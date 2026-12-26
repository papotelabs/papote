use super::*;

fn env(pairs: Vec<(&'static str, OsString)>) -> impl Fn(&str) -> Option<OsString> {
    move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
}

fn first_named(name: &'static str) -> impl FnOnce(&[PathBuf]) -> Option<PathBuf> {
    move |dirs| dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())
}

#[test]
fn the_override_wins_and_a_file_that_is_not_runnable_is_no_program() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("tool");
    std::fs::write(&program, b"").unwrap();
    let var = env(vec![("TOOL_PATH", program.clone().into_os_string())]);
    let found = locate(&var, "TOOL_PATH", |_| true, |_| None);
    assert_eq!(found, Some(program));
    assert_eq!(locate(&var, "TOOL_PATH", |_| false, |_| None), None);
}

#[test]
fn an_override_naming_no_file_does_not_fall_back_to_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("tool"), b"").unwrap();
    let var = env(vec![
        ("TOOL_PATH", dir.path().join("missing").into_os_string()),
        ("PATH", dir.path().into()),
    ]);
    assert_eq!(
        locate(&var, "TOOL_PATH", |_| true, first_named("tool")),
        None
    );
}

#[test]
fn without_an_override_the_search_reads_the_folders_of_path() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("tool");
    std::fs::write(&program, b"").unwrap();
    let empty = env(vec![
        ("TOOL_PATH", OsString::new()),
        ("PATH", dir.path().into()),
    ]);
    let found = locate(&empty, "TOOL_PATH", |_| true, first_named("tool"));
    assert_eq!(found, Some(program));
    let nothing = env(Vec::new());
    assert_eq!(
        locate(&nothing, "TOOL_PATH", |_| true, first_named("tool")),
        None
    );
}
