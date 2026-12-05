//! What a cloned repository could make Security run, and what a scanner's container reaches: a
//! repository config that names a program refuses the scan before any git or scanner runs
//! (`hardening.rs`), cargo-audit runs as itself, Docker gives the network only to the scanners
//! that need it, and an audit's advisory link is https or nothing.

use serde_json::json;

use super::{call, commit_all, github_token, plugin_with, printed, repo, sh, tick, write};
use crate::host::Spawn;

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

/// The first program a scanner started through Docker, its image missing from the PATH.
fn docker_run(settings: serde_json::Value, scanner: &str, files: &[(&str, &str)]) -> Spawn {
    let lab = repo();
    for (path, text) in files {
        write(&lab, path, text);
    }
    if !files.is_empty() {
        commit_all(&lab);
    }
    let (mut p, spawned) = plugin_with(&lab, settings, &[("docker", printed("{}"))]);
    call(&mut p, "scan", json!({ "start": [scanner] })).unwrap();
    tick(&mut p);
    let first = spawned.borrow().first().cloned().unwrap_or_else(|| panic!("{scanner} started nothing"));
    assert_eq!((first.program.as_str(), first.args[0].as_str()), ("docker", "run"));
    first
}

fn offline(spawn: &Spawn) -> bool {
    spawn.args.iter().any(|a| a == "--network=none")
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
