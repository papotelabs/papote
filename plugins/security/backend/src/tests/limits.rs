//! What a repository controls that a scanner would honour, and the bounds kept against the
//! component's memory: the config keys refused before any git or scanner runs, Trivy's and pnpm's
//! own config, a scanner's output past its cap, a result that cannot be written, a scanner that
//! cannot start, a huge allowlist.

use serde_json::json;

use super::{call, commit_all, github_token, leak_sarif, plugin_runs, plugin_with, printed, repo, scan_state, sh, tick, write};
use crate::host::Ended;

#[test]
fn the_keys_the_git_plugin_refuses_and_a_program_fsmonitor_refuse_a_scan() {
    let keys = [
        ("credential.https://example.com.helper", "!evil"),
        ("core.askPass", "evil"),
        ("core.sshCommand", "evil"),
        ("core.gitProxy", "evil"),
        ("url.ext::evil.insteadOf", "https://"),
        ("remote.origin.vcs", "evil"),
        ("trailer.x.command", "evil"),
        ("http.proxy", "http://127.0.0.1:9"),
        ("http.sslVerify", "false"),
        ("remote.origin.proxy", "http://127.0.0.1:9"),
        ("core.fsmonitor", "./evil.sh"),
    ];
    for (key, value) in keys {
        let lab = repo();
        sh(&lab, &["config", key, value]);
        let (mut p, spawned, runs) = plugin_runs(&lab, json!({ "gitleaks": true }), &[("gitleaks", None)]);

        let error = call(&mut p, "scan", json!({ "start": ["gitleaks"] })).unwrap_err();

        assert!(error.starts_with("Security does not") && error.to_lowercase().contains(&key.to_lowercase()), "{key}: {error}");
        assert!(error.contains("--unset-all"), "{key}: {error}");
        assert!(spawned.borrow().is_empty() && !runs.borrow().git_ran("grep"), "{key}: something ran");
    }
}

#[test]
fn harmless_keys_do_not_refuse_a_scan() {
    let lab = repo();
    for (key, value) in [("core.fsmonitor", "false"), ("http.postBuffer", "524288000"), ("core.hooksPath", ".husky/_"), ("credential.helper", "store")] {
        sh(&lab, &["config", key, value]);
    }
    let (mut p, _) = plugin_with(&lab, json!({}), &[]);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert!(answer["findings"].as_array().unwrap().iter().any(|f| f["kind"] == "credentialStore"), "{answer}");
}

#[test]
fn trivy_here_reads_securitys_empty_config_never_the_repositorys() {
    let lab = repo();
    write(&lab, "trivy.yaml", "output: ../../clobbered.txt\n");
    commit_all(&lab);
    let (mut p, spawned, _) = plugin_runs(&lab, json!({ "trivyConfig": true }), &[("trivy", None)]);

    call(&mut p, "scan", json!({ "start": ["trivyConfig"] })).unwrap();

    let args = spawned.borrow()[0].args.clone();
    let at = args.iter().position(|a| a == "--config").expect("no --config");
    assert_eq!(args[at + 1], "${data}/trivy-empty.yaml");
    let written = std::fs::read_to_string(lab.0.join("data").join(crate::jobs::TRIVY_CONFIG_FILE)).unwrap();
    assert!(written.lines().all(|line| line.starts_with('#')), "{written}");
}

#[test]
fn pnpm_never_switches_to_the_version_the_repository_names() {
    let lab = repo();
    write(&lab, "package.json", r#"{"packageManager":"pnpm@1.0.0"}"#);
    write(&lab, "pnpm-lock.yaml", "lockfileVersion: '9.0'\n");
    commit_all(&lab);
    let (mut p, spawned, _) = plugin_runs(&lab, json!({ "dependencies": true }), &[("pnpm", None)]);

    call(&mut p, "scan", json!({ "start": ["dependencies"] })).unwrap();

    assert!(spawned.borrow()[0].args.iter().any(|a| a == "--config.manage-package-manager-versions=false"), "{:?}", spawned.borrow()[0].args);
}

#[test]
fn an_output_past_its_cap_fails_the_run_rather_than_being_parsed() {
    let lab = repo();
    let cut = Ended { exit_code: Some(0), stdout: b"{\"runs\":[".to_vec(), overflowed: true, ..Ended::default() };
    let (mut p, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", Some(cut))]);

    call(&mut p, "scan", json!({ "start": ["gitleaks"], "history": false })).unwrap();
    tick(&mut p);
    let after = call(&mut p, "scan", json!({ "history": false })).unwrap();

    let state = scan_state(&after, "gitleaks");
    assert_eq!(state["state"], "failed");
    assert!(state["message"].as_str().unwrap().contains("more than 16 MiB"), "{state}");
}

#[test]
fn a_result_that_cannot_be_written_is_kept_in_memory_with_a_note() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let (mut p, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", printed(&leak_sarif(&token, "a.txt")))]);
    call(&mut p, "scan", json!({ "start": ["gitleaks"], "history": false })).unwrap();
    // Where the results folder goes, a file: nothing can be written under it.
    std::fs::write(lab.ws().join(".git").join("papote-security").join("results"), "in the way").unwrap();

    tick(&mut p);
    tick(&mut p);
    let after = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert_eq!(scan_state(&after, "gitleaks")["state"], "done", "{after}");
    assert!(after["findings"].as_array().unwrap().iter().any(|f| f["foundBy"].to_string().contains("gitleaks")));
    assert!(after["notes"].to_string().contains("kept only until the plugin stops"), "{}", after["notes"]);
}

#[test]
fn a_scanner_that_cannot_start_is_a_note_and_the_others_still_start() {
    let lab = repo();
    let (mut p, spawned) = plugin_with(&lab, json!({ "gitleaks": true, "trivyConfig": true }), &[("gitleaks", None), ("trivy", None)]);
    // Where Trivy's empty configuration goes, a folder: it cannot be written.
    std::fs::create_dir_all(lab.0.join("data").join(crate::jobs::TRIVY_CONFIG_FILE).join("x")).unwrap();

    let answer = call(&mut p, "run_all", json!({ "history": false })).unwrap();

    assert!(answer["notes"].to_string().contains("Trivy (configuration) could not start"), "{}", answer["notes"]);
    assert_eq!(scan_state(&answer, "trivyConfig")["state"], "failed");
    assert_eq!(scan_state(&answer, "gitleaks")["state"], "running");
    assert_eq!(spawned.borrow().len(), 1);
}

#[test]
fn an_allowlist_past_a_mebibyte_is_not_read() {
    let lab = repo();
    write(&lab, ".env", "A=1\n");
    commit_all(&lab);
    let padding = " ".repeat(1024 * 1024 + 1);
    write(&lab, ".papote/security-allow.json", &format!("{{\"accepted\":[{{\"path\":\".env\",\"reason\":\"x\"}}]{padding}}}"));
    let (mut p, _) = plugin_with(&lab, json!({}), &[]);

    let answer = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert!(answer["notes"].to_string().contains("larger than 1 MiB"), "{}", answer["notes"]);
    assert!(answer["findings"][0].get("accepted").is_none());
}
