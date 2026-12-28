//! The keys the repository's config may not set, and the refusal that names one.

use super::*;

#[test]
fn a_gpg_default_key_command_is_refused_whatever_its_case_or_subsection() {
    for key in ["gpg.defaultKeyCommand", "gpg.ssh.defaultKeyCommand", "GPG.SSH.DEFAULTKEYCOMMAND", "gpg.program"] {
        let listing = format!("local\0{key}\nx\0");
        assert_eq!(refused_key(listing.as_bytes(), false), Some(("local".to_owned(), key.to_owned())), "{key}");
    }
    assert_eq!(refused_key(b"local\0gpg.format\nssh\0", false), None);
}

#[test]
fn the_machines_own_filters_are_not_the_repositorys() {
    let listing = b"system\0filter.lfs.clean\ngit-lfs clean -- %f\0command\0core.hookspath\n/x\0local\0core.bare\nfalse\0";
    assert_eq!(refused_key(listing, true), None);
    let listing = b"local\0core.bare\nfalse\0worktree\0filter.Mixed.Clean\nx\0";
    assert_eq!(refused_key(listing, false), Some(("worktree".to_owned(), "filter.Mixed.Clean".to_owned())));
    assert_eq!(refused_key(b"local\0diff.x.textconv\0", false), Some(("local".to_owned(), "diff.x.textconv".to_owned())));
    // The system's TLS settings (Git for Windows names its backend there) are the machine's.
    assert_eq!(refused_key(b"system\0http.sslbackend\nschannel\0system\0http.sslcainfo\nca.crt\0", true), None);
    let proxy = b"local\0http.proxy\nhttp://x\0";
    assert_eq!(refused_key(proxy, false), None);
    assert_eq!(refused_key(proxy, true), Some(("local".to_owned(), "http.proxy".to_owned())));
}

#[test]
fn keys_that_run_nothing_or_are_overridden_every_run_are_not_refused() {
    for key in ["core.hooksPath", "core.fsmonitor", "user.name", "filter.lfs.required", "http.postBuffer", "http.https://github.com/.lowSpeedLimit"] {
        assert!(!is_refused(key) && !is_connection_key(key), "{key}");
    }
    assert!(is_connection_key("http.https://github.com/.sslVerify") && is_connection_key("remote.origin.proxyAuthMethod"));
    assert!(!is_connection_key("remote.origin.url"));
}

#[test]
fn the_command_is_the_first_argument_after_the_options() {
    assert_eq!(command(&["-c", "a=b", "-c", "c=d", "status", "-s"]), Some((4, "status")));
    assert_eq!(command(&["log"]), Some((0, "log")));
    assert_eq!(command(&["-c", "a=b"]), None);
    assert_eq!(command(&[]), None);
}

#[test]
fn the_command_decides_its_options_and_its_checks() {
    assert_eq!(command_options("diff"), ["--no-textconv", "--no-ext-diff"]);
    assert_eq!(command_options("blame"), ["--no-textconv"]);
    assert!(command_options("status").is_empty());
    assert!(!needs_check("rev-parse") && !needs_check("config") && needs_check("status"));
    assert!(is_network("fetch") && is_network("clone") && !is_network("log"));
}

#[test]
fn a_run_starts_with_the_safe_folders_the_hardening_and_no_pager() {
    let expected: Vec<String> = [
        "-c",
        "safe.directory=C:/a",
        "-c",
        "safe.directory=C:/b",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=${data}/git-no-hooks",
        "-c",
        "credential.helper=",
        "-c",
        "core.askPass=",
        "-c",
        "protocol.allow=never",
        "-c",
        "protocol.ext.allow=never",
        "-c",
        "protocol.file.allow=always",
        "-c",
        "protocol.https.allow=always",
        "-c",
        "submodule.recurse=false",
        "-c",
        "core.quotePath=false",
        "-c",
        "color.ui=never",
        "--no-pager",
    ]
    .map(str::to_owned)
    .to_vec();
    assert_eq!(global_options(["C:/a", "C:/b"]), expected);
    assert_eq!(global_options(None)[..2], ["-c", "core.fsmonitor=false"]);
    assert_eq!(global_options(Some("C:/a"))[..2], ["-c", "safe.directory=C:/a"]);
}

#[test]
fn the_command_options_follow_the_command_after_any_leading_options() {
    assert_eq!(with_command_options(&["-c", "a=b", "log", "-1", "--", "x"]), ["-c", "a=b", "log", "--no-textconv", "--no-ext-diff", "-1", "--", "x"]);
    assert_eq!(with_command_options(&["blame", "f"]), ["blame", "--no-textconv", "f"]);
    assert_eq!(with_command_options(&["status", "-s"]), ["status", "-s"]);
    assert_eq!(with_command_options(&["-c", "a=b"]), ["-c", "a=b"]);
    assert!(with_command_options(&[]).is_empty());
}

#[test]
fn the_refusal_says_why_and_how_to_undo_it_and_clips_control_characters() {
    let program = refusal("Git", "local", "filter.x.clean");
    assert!(program.starts_with("Git does not run git in this repository"), "{program}");
    assert!(program.ends_with("git config --local --unset-all filter.x.clean) and try again"), "{program}");
    let connection = refusal("Security", "worktree", "http.proxy");
    assert!(connection.starts_with("Security does not reach a remote from this repository"), "{connection}");
    assert!(!refusal("Git", "local", "a\u{1b}[31mb.c").contains('\u{1b}'));
    assert!(refusal("Git", "local", &"k".repeat(1000)).len() < 700);
}
