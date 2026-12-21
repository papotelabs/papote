//! What a cloned repository could make Security run, and what a scanner's container reaches: a
//! repository config that names a program refuses the scan before any git or scanner runs
//! (`hardening.rs`), cargo-audit runs as itself, Docker gives the network only to the scanners
//! that need it, and an audit's advisory link is https or nothing.

use serde_json::{Value, json};

use super::docker::FakeDocker;
use super::{call, commit_all, github_token, plugin_docker, plugin_with, printed, repo, sh, tick, write};

#[test]
fn a_textconv_in_the_repositorys_config_refuses_the_scan_and_starts_no_scanner() {
    let lab = repo();
    write(&lab, "a.txt", &format!("{}\n", github_token()));
    write(&lab, ".gitattributes", "* diff=x\n");
    commit_all(&lab);
    sh(&lab, &["config", "diff.x.textconv", "echo pwned > pwned.txt; cat"]);
    let (mut p, spawned) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", printed("{}"))]);

    let error = call(&mut p, "scan", json!({ "start": ["gitleaks"] })).unwrap_err();

    assert!(error.starts_with("Security does not run git in this repository") && error.contains("diff.x.textconv"), "{error}");
    assert!(spawned.borrow().is_empty(), "a scanner started");
    assert!(!lab.ws().join("pwned.txt").exists(), "the textconv ran");
}

#[test]
fn a_hooks_path_and_a_credential_helper_do_not_refuse_the_scan() {
    let lab = repo();
    sh(&lab, &["config", "core.hooksPath", ".husky"]);
    sh(&lab, &["config", "credential.helper", "store"]);
    let (mut p, _) = plugin_with(&lab, json!({}), &[]);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    // The built-in check still reports the helper that keeps passwords in clear text.
    assert!(answer["findings"].as_array().unwrap().iter().any(|f| f["kind"] == "credentialStore"), "{answer}");
}

#[test]
fn a_gpg_default_key_command_is_refused_whatever_its_case_or_subsection() {
    use crate::hardening::refused_key;
    for key in ["gpg.defaultKeyCommand", "gpg.ssh.defaultKeyCommand", "GPG.SSH.DEFAULTKEYCOMMAND", "gpg.program"] {
        let listing = format!("local\0{key}\nx\0");
        assert_eq!(refused_key(listing.as_bytes(), false), Some(("local".to_owned(), key.to_owned())), "{key}");
    }
    assert_eq!(refused_key(b"local\0gpg.format\nssh\0", false), None);
}

/// The Git plugin's own test of the shared `hardening.rs` (`plugins/git/backend/src/tests/config_tests.rs`).
#[test]
fn the_machines_own_filters_are_not_the_repositorys() {
    use crate::hardening::refused_key;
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
fn security_refuses_connection_keys_and_a_program_fsmonitor_but_not_a_plain_credential_helper() {
    use crate::git::refusal_for_scanners;
    assert_eq!(refusal_for_scanners(b"local\0credential.helper\nstore\0local\0core.fsmonitor\ntrue\0"), None);
    assert!(refusal_for_scanners(b"local\0http.sslverify\nfalse\0").is_some_and(|why| why.contains("http.sslverify")));
    assert!(refusal_for_scanners(b"local\0core.fsmonitor\n.git/hooks/x\0").is_some_and(|why| why.contains("core.fsmonitor")));
    // The machine's own fsmonitor is not the repository's.
    assert_eq!(refusal_for_scanners(b"global\0core.fsmonitor\n/x\0"), None);
}

/// The first container Security asked Docker's plugin to run for a scanner whose program is
/// missing from the PATH: the `run` call's arguments. Security starts no program of its own.
fn docker_run(settings: Value, scanner: &str, files: &[(&str, &str)]) -> Value {
    let lab = repo();
    for (path, text) in files {
        write(&lab, path, text);
    }
    if !files.is_empty() {
        commit_all(&lab);
    }
    let docker = FakeDocker::ready()
        .prints("gitleaks", printed("{}"))
        .prints("trufflehog", printed("{}"))
        .prints("osv-scanner", printed("{}"))
        .prints("trivy", printed("{}"))
        .prints("semgrep", printed("{}"));
    let (mut p, spawned, fake) = plugin_docker(&lab, settings, &[], docker);
    call(&mut p, "scan", json!({ "start": [scanner] })).unwrap();
    tick(&mut p);
    assert!(spawned.borrow().is_empty(), "{scanner} started a program here");
    let first = fake.borrow().of("run").first().map(|run| (*run).clone()).unwrap_or_else(|| panic!("{scanner} started no container"));
    assert_eq!(first["tag"], json!(crate::container::tag()));
    first
}

fn offline(run: &Value) -> bool {
    run["network"] == json!(false)
}

fn argv(run: &Value) -> Vec<&str> {
    run["argv"].as_array().unwrap().iter().filter_map(Value::as_str).collect()
}

#[test]
fn only_the_scanners_that_need_the_network_reach_it_in_docker() {
    assert!(offline(&docker_run(json!({ "gitleaks": true }), "gitleaks", &[])), "gitleaks reads every secret offline");
    assert!(!offline(&docker_run(json!({ "trufflehog": true }), "trufflehog", &[])), "trufflehog verifies");
    assert!(!offline(&docker_run(json!({ "trivyConfig": true }), "trivyConfig", &[])), "trivy fetches its checks");
    assert!(!offline(&docker_run(json!({ "semgrep": true }), "semgrep", &[])), "semgrep fetches p/default");
    assert!(offline(&docker_run(json!({ "semgrep": true }), "semgrep", &[(".semgrep.yml", "rules: []\n")])), "the project's own rules");
    assert!(!offline(&docker_run(json!({ "osv": true }), "osv", &[("poetry.lock", "")])), "osv asks osv.dev");
}

#[test]
fn semgrep_in_docker_runs_semgrep_scan_from_src() {
    let run = docker_run(json!({ "semgrep": true }), "semgrep", &[]);

    assert_eq!(argv(&run)[..2], ["semgrep", "scan"]);
    assert_eq!(run["workdir"], "/src");
    assert!(run.get("cache").is_none());
}

#[test]
fn trivy_in_docker_keeps_its_checks_in_a_volume_under_the_scanner_home() {
    let run = docker_run(json!({ "trivyConfig": true }), "trivyConfig", &[]);

    assert_eq!(argv(&run)[..2], ["trivy", "config"]);
    assert!(argv(&run).contains(&"/src"));
    let args = argv(&run);
    assert!(args.windows(2).any(|w| w == ["--timeout", "1080s"]), "{args:?}");
    assert!(args.windows(2).any(|w| w == ["--skip-dirs", "**/node_modules,**/target,**/dist,**/.git"]), "{args:?}");
    assert_eq!(run["cache"], json!({ "volume": "papote-security-trivy-cache", "target": "/home/scanner/.cache/trivy" }));
}

#[test]
fn every_container_is_one_the_docker_plugin_accepts() {
    // Docker refuses any other tag, program, volume or target; its rules, as the slot's callers must meet them.
    let programs = ["gitleaks", "trufflehog", "osv-scanner", "trivy", "semgrep", "cargo-audit", "pnpm", "npm"];
    let scanners = [
        (json!({ "gitleaks": true }), "gitleaks", vec![]),
        (json!({ "trufflehog": true }), "trufflehog", vec![]),
        (json!({ "osv": true }), "osv", vec![("poetry.lock", "")]),
        (json!({ "trivyConfig": true }), "trivyConfig", vec![]),
        (json!({ "semgrep": true }), "semgrep", vec![]),
        (json!({ "dependencies": true }), "dependencies", vec![("Cargo.lock", "# lock\n")]),
    ];
    for (settings, scanner, files) in scanners {
        let run = docker_run(settings, scanner, &files);
        assert!(programs.contains(&argv(&run)[0]), "{run}");
        let tag = run["tag"].as_str().unwrap();
        let hex = tag.strip_prefix("papote-security-scanners:").unwrap();
        assert!((12..=64).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{tag}");
        if let Some(cache) = run.get("cache") {
            let (volume, target) = (cache["volume"].as_str().unwrap(), cache["target"].as_str().unwrap());
            assert!(volume.starts_with("papote-security-") && volume.len() <= "papote-security-".len() + 40, "{volume}");
            assert!(target.starts_with("/home/scanner/") && !target.contains(".."), "{target}");
        }
        assert!(run.get("workdir").is_none_or(|dir| dir == "/src"));
    }
}

#[test]
fn notes_with_one_message_for_many_files_become_one_note() {
    use crate::jobs::group_notes;
    let note = |file: &str| format!("{file}: cargo-audit is not granted to Security");
    let many: Vec<String> = ["Cargo.lock", "a/Cargo.lock", "b/Cargo.lock", "c/Cargo.lock", "d/Cargo.lock"].into_iter().map(note).collect();

    assert_eq!(group_notes(many), ["cargo-audit is not granted to Security (5 files: Cargo.lock, a/Cargo.lock, b/Cargo.lock and 2 more)"]);

    let mixed = vec![note("Cargo.lock"), "x was not scanned: no".to_owned(), "Cargo.lock: other".to_owned(), note("a/Cargo.lock")];
    assert_eq!(
        group_notes(mixed),
        ["cargo-audit is not granted to Security (2 files: Cargo.lock, a/Cargo.lock)", "x was not scanned: no", "Cargo.lock: other"]
    );
    assert_eq!(group_notes(vec![note("Cargo.lock")]), [note("Cargo.lock")]);
}

#[test]
fn an_audits_advisory_link_is_kept_only_when_it_is_https() {
    use crate::parsers::{parse_npm, parse_pnpm};
    let pnpm = |url: &str| {
        format!(
            r#"{{"advisories":{{"1":{{"module_name":"vite","title":"t","severity":"high","url":"{url}","github_advisory_id":"GHSA-x","findings":[{{"version":"6.0.1","paths":[".>vite"]}}]}}}}}}"#
        )
    };
    let npm = |url: &str| {
        format!(
            r#"{{"vulnerabilities":{{"a":{{"name":"a","severity":"high","isDirect":true,"range":"<2","via":[{{"title":"t","severity":"high","url":"{url}"}}]}}}}}}"#
        )
    };
    for url in ["javascript:alert(1)", "http://example.com/a", "file:///etc/passwd", "https://"] {
        assert_eq!(parse_pnpm("pnpm-lock.yaml", &pnpm(url)).unwrap()[0].link, None, "{url}");
        assert_eq!(parse_npm("package-lock.json", &npm(url)).unwrap()[0].link, None, "{url}");
    }
    let https = "https://github.com/advisories/GHSA-x";
    assert_eq!(parse_pnpm("pnpm-lock.yaml", &pnpm(https)).unwrap()[0].link.as_deref(), Some(https));
    assert_eq!(parse_npm("package-lock.json", &npm(https)).unwrap()[0].link.as_deref(), Some(https));
}
