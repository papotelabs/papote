//! The `run` op's `hide`: the folders a scanner run does not see, each under an empty tmpfs.

use serde_json::json;

use super::Setup;
use super::security::{TAG, call, run_args, started};
use crate::security_hide::{MAX_HIDDEN, MAX_HIDDEN_BYTES, valid_hidden};

#[test]
fn each_hidden_folder_gets_an_empty_read_only_tmpfs_before_the_image() {
    let mut setup = Setup::new(&[]);
    call(&mut setup, run_args(json!({ "hide": [".papote/work", "plugins/x/node_modules", "dir with spaces=1"] }))).unwrap();

    let args = started(&setup).remove(0).0.args;
    let mounts: Vec<&str> = args.windows(2).filter(|pair| pair[0] == "--mount").map(|pair| pair[1].as_str()).collect();
    assert_eq!(
        mounts,
        [
            "type=tmpfs,dst=/src/.papote/work,tmpfs-size=4096,tmpfs-mode=0555,readonly",
            "type=tmpfs,dst=/src/plugins/x/node_modules,tmpfs-size=4096,tmpfs-mode=0555,readonly",
            "type=tmpfs,dst=/src/dir with spaces=1,tmpfs-size=4096,tmpfs-mode=0555,readonly",
        ]
    );
    let image = args.iter().position(|arg| arg == TAG).unwrap();
    assert!(args.iter().rposition(|arg| arg == "--mount").unwrap() < image, "the mounts are Docker's flags, not the scanner's: {args:?}");
    assert!(args.contains(&"${workspace}:/src:ro".to_owned()), "the repository is still mounted read-only");
}

#[test]
fn no_hide_or_an_empty_one_adds_no_mount() {
    for extra in [json!({}), json!({ "hide": null }), json!({ "hide": [] })] {
        let mut setup = Setup::new(&[]);
        call(&mut setup, run_args(extra.clone())).unwrap();
        assert!(!started(&setup)[0].0.args.contains(&"--mount".to_owned()), "{extra}");
    }
}

#[test]
fn hide_names_only_folders_under_src_and_never_another_mount_option() {
    for path in ["a", ".git-ignored", "a/b/c", "dir with spaces", "a=b", "é"] {
        assert!(valid_hidden(path), "{path:?}");
    }
    for path in ["", "/etc", "a/", "/", "a//b", ".", "./a", "a/..", "../x", "a,readonly=false", "a\"b", "a\\b", "a\nb", "a\0b"] {
        assert!(!valid_hidden(path), "{path:?}");
        let mut setup = Setup::new(&[]);
        assert!(call(&mut setup, run_args(json!({ "hide": [path] }))).is_err(), "{path:?}");
        assert!(started(&setup).is_empty(), "{path:?} reached docker");
    }
    for hide in [json!("target"), json!([5]), json!({ "a": 1 })] {
        let mut setup = Setup::new(&[]);
        assert!(call(&mut setup, run_args(json!({ "hide": hide }))).is_err(), "{hide}");
    }
}

#[test]
fn hide_is_limited_in_count_and_in_length() {
    let many: Vec<String> = (0..=MAX_HIDDEN).map(|n| format!("d{n}")).collect();
    let mut setup = Setup::new(&[]);
    // The first run keeps running while the second call is checked.
    *setup.hold.lock().unwrap() = true;
    assert!(call(&mut setup, run_args(json!({ "hide": many[..MAX_HIDDEN] }))).is_ok());
    assert!(call(&mut setup, run_args(json!({ "hide": many }))).unwrap_err().contains("folders"));

    let long = "a".repeat(MAX_HIDDEN_BYTES / 2 + 1);
    let mut setup = Setup::new(&[]);
    assert!(call(&mut setup, run_args(json!({ "hide": [long, long] }))).unwrap_err().contains("bytes"));
    assert!(started(&setup).is_empty());
}

#[test]
fn papote_semgrep_is_a_program_a_run_may_start() {
    let mut setup = Setup::new(&[]);
    call(&mut setup, run_args(json!({ "argv": ["papote-semgrep", "scan", "."] }))).unwrap();
    let args = started(&setup).remove(0).0.args;
    assert_eq!(args[args.len() - 4..], [TAG, "papote-semgrep", "scan", "."]);
}
