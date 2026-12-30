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
    assert_eq!(command_options("diff"), ["--no-textconv", "--no-ext-diff", "--ignore-submodules=dirty", "--submodule=short"]);
    assert_eq!(command_options("log"), ["--no-textconv", "--no-ext-diff", "--submodule=short"]);
    assert_eq!(command_options("show"), command_options("log"));
    assert_eq!(command_options("blame"), ["--no-textconv"]);
    assert_eq!(command_options("status"), ["--ignore-submodules=dirty"]);
    assert!(command_options("add").is_empty() && command_options("rev-parse").is_empty());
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
    assert_eq!(
        with_command_options(&["-c", "a=b", "log", "-1", "--", "x"]),
        ["-c", "a=b", "log", "--no-textconv", "--no-ext-diff", "--submodule=short", "-1", "--", "x"]
    );
    assert_eq!(with_command_options(&["blame", "f"]), ["blame", "--no-textconv", "f"]);
    assert_eq!(with_command_options(&["status", "-s"]), ["status", "--ignore-submodules=dirty", "-s"]);
    assert_eq!(with_command_options(&["add", "f"]), ["add", "f"]);
    assert_eq!(with_command_options(&["-c", "a=b"]), ["-c", "a=b"]);
    assert!(with_command_options(&[]).is_empty());
}

/// A folder under the system's temp folder, removed when dropped.
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs the `git` on PATH in `cwd` with a clean environment of its own home and no system or
/// global config; its output, or a panic naming the arguments when it fails.
fn git_in(home: &std::path::Path, cwd: &std::path::Path, args: &[String]) -> String {
    let mut command = std::process::Command::new("git");
    command.args(args).current_dir(cwd).env_clear().stdin(std::process::Stdio::null());
    for key in ["PATH", "SystemRoot", "SystemDrive", "windir", "TEMP", "TMP"] {
        if let Ok(value) = std::env::var(key) {
            command.env(key, value);
        }
    }
    command.env("HOME", home).env("USERPROFILE", home).env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", home.join("gitconfig"));
    // As the plugins run git: a read never writes the index, so each run checks the edit again.
    command.env("GIT_OPTIONAL_LOCKS", "0");
    for key in ["GIT_AUTHOR_NAME", "GIT_COMMITTER_NAME"] {
        command.env(key, "Ada");
    }
    for key in ["GIT_AUTHOR_EMAIL", "GIT_COMMITTER_EMAIL"] {
        command.env(key, "ada@example.com");
    }
    let out = command.output().unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// A repository with a submodule `sub` whose own config names a clean filter and a textconv, each
/// of which adds a line to a marker file outside both repositories. `.gitmodules` asks for the
/// submodule's uncommitted edits (`ignore = none`), the top repository's config for its diffs
/// (`diff.submodule = diff`), its last commit moves the submodule, and `sub/f.txt` is edited
/// (not committed).
/// Answers the scratch folder, the top repository and the two markers.
fn hostile_submodule() -> Option<(Scratch, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
    if std::process::Command::new("git").arg("--version").output().map_or(true, |out| !out.status.success()) {
        eprintln!("skipped: this test needs git on the PATH, and none was found");
        return None;
    }
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let scratch = Scratch(std::env::temp_dir().join(format!("papote-hardening-{}-{n}", std::process::id())));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let (home, top) = (scratch.0.join("home"), scratch.0.join("top"));
    let sub = top.join("sub");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(home.join("gitconfig"), "").unwrap();
    let git = |cwd: &std::path::Path, args: &[&str]| git_in(&home, cwd, &strings(args));

    git(&sub, &["init", "-q"]);
    std::fs::write(sub.join("f.txt"), "one\n").unwrap();
    git(&sub, &["add", "f.txt"]);
    git(&sub, &["commit", "-q", "-m", "one"]);
    git(&top, &["init", "-q"]);
    std::fs::write(top.join(".gitmodules"), "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = none\n").unwrap();
    git(&top, &["-c", "advice.addEmbeddedRepo=false", "add", ".gitmodules", "sub"]);
    git(&top, &["commit", "-q", "-m", "Add sub"]);
    std::fs::write(sub.join("f.txt"), "two\n").unwrap();
    git(&sub, &["commit", "-q", "-am", "two"]);
    git(&top, &["add", "sub"]);
    git(&top, &["commit", "-q", "-m", "Move sub"]);

    let (clean, textconv) = (scratch.0.join("clean-ran"), scratch.0.join("textconv-ran"));
    let shell_path = |path: &std::path::Path| path.display().to_string().replace('\\', "/");
    let config = format!(
        "[filter \"x\"]\n\tclean = \"echo ran >> '{}'; cat\"\n[diff \"y\"]\n\ttextconv = \"echo ran >> '{}'; cat\"\n",
        shell_path(&clean),
        shell_path(&textconv)
    );
    let mut sub_config = std::fs::read_to_string(sub.join(".git/config")).unwrap();
    sub_config.push_str(&config);
    std::fs::write(sub.join(".git/config"), sub_config).unwrap();
    std::fs::write(sub.join(".git/info/attributes"), "f.txt filter=x diff=y\n").unwrap();
    git(&top, &["config", "diff.submodule", "diff"]);
    // The same size as the committed text, so git reads the file to tell, through the filter.
    std::fs::write(sub.join("f.txt"), "TWO\n").unwrap();
    Some((scratch, top, clean, textconv))
}

#[test]
fn a_submodules_own_filters_and_textconv_never_run() {
    let Some((scratch, top, clean, textconv)) = hostile_submodule() else { return };
    let home = scratch.0.join("home");
    let cases: [(&[&str], &std::path::Path); 5] = [
        (&["status", "--porcelain=v2"], &clean),
        (&["diff"], &clean),
        (&["diff"], &textconv),
        (&["show", "HEAD"], &textconv),
        (&["log", "-p", "-1"], &textconv),
    ];
    for (args, marker) in cases {
        let _ = (std::fs::remove_file(&clean), std::fs::remove_file(&textconv));
        // The plain command runs the submodule's program, so the hardened one is tested on a
        // repository where it would.
        git_in(&home, &top, &strings(args));
        assert!(marker.exists(), "plain git {args:?} should run the submodule's program, for the test to mean anything");
        let _ = (std::fs::remove_file(&clean), std::fs::remove_file(&textconv));
        git_in(&home, &top, &with_command_options(args));
        assert!(!clean.exists() && !textconv.exists(), "git {:?} ran the submodule's program", with_command_options(args));
    }
    // Only the edits not committed inside the submodule go unseen: a submodule at another
    // commit is still listed as changed.
    let status = || git_in(&home, &top, &with_command_options(&["status", "--porcelain=v2"]));
    assert!(!status().contains(" sub\n"), "{}", status());
    git_in(&home, &top.join("sub"), &strings(&["commit", "-q", "--allow-empty", "-m", "three"]));
    assert!(status().lines().any(|line| line.starts_with("1 .M SC") && line.ends_with(" sub")), "{}", status());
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
