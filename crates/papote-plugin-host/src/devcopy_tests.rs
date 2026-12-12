use super::*;
use papote_core::plugin::manifest::parse;
use serde_json::json;

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn manifest(value: serde_json::Value) -> Manifest {
    parse(&value.to_string()).unwrap()
}

#[test]
fn a_native_backend_copies_its_program_and_the_files_it_names() {
    let src = tempfile::tempdir().unwrap();
    write(src.path(), "main.mjs", "");
    write(src.path(), "views/tab.js", "");
    let m = manifest(
        json!({ "id": "teller", "name": "T", "version": "0.0.1", "api": 1, "power": true,
        "backend": { "kind": "native", "run": ["node", "main.mjs", "--flag", "absent.js"] },
        "permissions": { "programs": { "always": ["node"] } },
        "contribute": { "shell.tab": [{ "id": "t", "title": "T", "view": "views/tab.js" }] } }),
    );
    assert_eq!(
        run_files(src.path(), &m),
        ["main.mjs", "plugin.json", "views/tab.js"],
        "node is a program on the PATH; a flag or a file not there is not copied"
    );
    let own = manifest(
        json!({ "id": "tool", "name": "T", "version": "0.0.1", "api": 1, "power": true,
        "backend": { "kind": "native", "run": ["./bin/tool"] } }),
    );
    write(src.path(), "bin/tool", "");
    assert_eq!(run_files(src.path(), &own), ["bin/tool", "plugin.json"]);
}

#[test]
fn a_wasm_backend_copies_its_component() {
    let src = tempfile::tempdir().unwrap();
    let m = manifest(
        json!({ "id": "demo", "name": "D", "version": "0.0.1", "api": 1,
        "backend": { "kind": "wasm", "component": "dist/demo.wasm" } }),
    );
    assert_eq!(run_files(src.path(), &m), ["dist/demo.wasm", "plugin.json"]);
}

#[test]
fn a_copy_holds_the_files_and_goes_when_dropped() {
    let src = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    write(src.path(), "plugin.json", "{}");
    write(src.path(), "dist/demo.wasm", "wasm");
    write(src.path(), "dist/other.bin", "not run");
    let m = manifest(
        json!({ "id": "demo", "name": "D", "version": "0.0.1", "api": 1,
        "backend": { "kind": "wasm", "component": "dist/demo.wasm" } }),
    );
    let first = make(root.path(), src.path(), &m).unwrap();
    let second = make(root.path(), src.path(), &m).unwrap();
    assert_ne!(first.dir(), second.dir(), "each start has its own copy");
    assert!(first.dir().starts_with(root.path().join("demo")));
    assert_eq!(
        std::fs::read_to_string(first.dir().join("dist/demo.wasm")).unwrap(),
        "wasm"
    );
    assert!(!first.dir().join("dist/other.bin").exists());
    // The source can be rebuilt while a copy runs.
    write(src.path(), "dist/demo.wasm", "rebuilt");
    assert_eq!(
        std::fs::read_to_string(first.dir().join("dist/demo.wasm")).unwrap(),
        "wasm"
    );
    let dir = first.dir().to_owned();
    drop(first);
    assert!(!dir.exists(), "removed once no process uses it");
    assert!(second.dir().exists());
}

#[test]
fn a_missing_file_fails_the_copy() {
    let src = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    write(src.path(), "plugin.json", "{}");
    let m = manifest(
        json!({ "id": "demo", "name": "D", "version": "0.0.1", "api": 1,
        "backend": { "kind": "wasm", "component": "dist/demo.wasm" } }),
    );
    let err = make(root.path(), src.path(), &m).unwrap_err();
    assert!(err.contains("dist/demo.wasm"), "{err}");
}

#[test]
fn the_sweep_removes_the_copies_of_servers_gone_and_spares_ours() {
    let root = tempfile::tempdir().unwrap();
    // No process has id 0 nor runs this long a number.
    let gone = root.path().join("demo").join("4294967290-1");
    let ours = root
        .path()
        .join("demo")
        .join(run_folders::run_folder_name(7));
    let other = root.path().join("demo").join("not-a-copy");
    for d in [&gone, &ours, &other] {
        std::fs::create_dir_all(d).unwrap();
    }
    sweep(root.path());
    assert!(!gone.exists());
    assert!(ours.exists());
    assert!(other.exists());
}
