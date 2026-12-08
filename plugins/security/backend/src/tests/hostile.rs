//! Hostile input: scanner reports that are malformed, oversized or deeply nested, finding paths
//! that leave the repository, allowlist files that are not what the plugin wrote, and a scanner
//! whose output holds a secret and is not the JSON expected. No answer, note or kept file may
//! hold a secret, and nothing may panic or take more than a few seconds.

use std::time::Instant;

use serde_json::{Value, json};

use super::{call, commit_all, github_token, plugin_with, printed, repo, scan_state, tick, write};
use crate::allowlist::{self, Marking, Unmarking};
use crate::parsers;
use crate::paths::{normalize, redact, relative_to};
use crate::report::{By, Issue, IssueKind, Report};

/// Runs `f` and fails when it took over `seconds`: the check for super-linear work.
fn within<T>(seconds: u64, f: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = f();
    assert!(started.elapsed().as_secs() < seconds, "took {:?}", started.elapsed());
    result
}

/// Texts that are not any scanner's report, however it is read.
fn junk() -> Vec<String> {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let deep_object = format!("{}1{}", r#"{"runs":"#.repeat(50_000), "}".repeat(50_000));
    vec![
        String::new(),
        " ".repeat(1_000_000),
        "null".into(),
        "true".into(),
        "[]".into(),
        "{}".into(),
        "\"x\"".into(),
        "42".into(),
        "\u{feff}{}".into(),
        "{\"runs\":5}".into(),
        "{\"runs\":null}".into(),
        "{\"runs\":[null,5,\"x\",[],{}]}".into(),
        "{\"runs\":[{\"results\":5}]}".into(),
        "{\"runs\":[{\"results\":[null,5,{},{\"locations\":5},{\"locations\":[null]},{\"ruleId\":5}]}]}".into(),
        "{\"results\":[{\"packages\":[{\"groups\":[{\"ids\":5,\"aliases\":\"x\"},{\"ids\":[5,null]}],\"vulnerabilities\":5}]}]}".into(),
        "{\"vulnerabilities\":{\"list\":[{}]}}".into(),
        "{\"advisories\":{\"1\":{}}}".into(),
        "{\"advisories\":{\"__proto__\":{\"module_name\":\"x\",\"title\":\"t\",\"severity\":\"high\"}}}".into(),
        "{\"error\":{\"message\":5}}".into(),
        "{\"__proto__\":{\"polluted\":true},\"runs\":[]}".into(),
        "{\"runs\":[{\"results\":[{\"ruleId\":\"x\",\"locations\":[{\"physicalLocation\":{\"artifactLocation\":{\"uri\":5},\"region\":{\"startLine\":-1}}}]}]}]}".into(),
        "{\"runs\":[{\"results\":[{\"ruleId\":\"x\",\"locations\":[{\"physicalLocation\":{\"region\":{\"startLine\":1e300}}}]}]}]}".into(),
        "\0\0\0".into(),
        "{\"runs\":[".repeat(10_000),
        deep,
        deep_object,
    ]
}

#[test]
fn no_parser_panics_on_a_report_that_is_not_the_json_it_expects() {
    for text in junk() {
        let _ = parsers::gitleaks(&text, true);
        let _ = parsers::gitleaks(&text, false);
        let _ = parsers::trivy_config(&text);
        let _ = parsers::trivy_image(&text, "img:1");
        let _ = parsers::semgrep(&text);
        let _ = parsers::osv(&text);
        let _ = parsers::trufflehog(&text);
        for manager in [parsers::Manager::Cargo, parsers::Manager::Pnpm, parsers::Manager::Npm] {
            let _ = parsers::audit(manager, "Cargo.lock", &text, "stderr");
            let _ = parsers::audit(manager, "Cargo.lock", "", &text);
        }
        let _ = parsers::parse_cargo("Cargo.lock", &text);
        let _ = parsers::parse_pnpm("pnpm-lock.yaml", &text);
        let _ = parsers::parse_npm("package-lock.json", &text);
    }
}

#[test]
fn a_parse_error_never_quotes_the_report() {
    let token = github_token();
    let broken = format!("{{\"runs\": [ {{\"results\": [{{\"snippet\": {{\"text\": \"{token}\"}} }} ,, ]");
    let errors = [
        parsers::gitleaks(&broken, true).unwrap_err(),
        parsers::semgrep(&broken).unwrap_err(),
        parsers::trivy_config(&broken).unwrap_err(),
        parsers::osv(&broken).unwrap_err(),
    ];
    for error in errors {
        assert!(!error.contains(&token), "{error}");
    }
    let wrong = format!("{{\"runs\": \"{token}\"}}");
    assert!(!parsers::gitleaks(&wrong, true).unwrap_err().contains(&token));
}

#[test]
fn a_report_of_a_hundred_thousand_findings_is_read_in_bounded_time() {
    let result = r#"{"ruleId":"r","locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a.rs"},"region":{"startLine":1,"snippet":{"text":"let x = 1;"}}}}],"message":{"text":"m"}}"#;
    let report = format!(r#"{{"runs":[{{"tool":{{"driver":{{"rules":[{{"id":"r","name":"n"}}]}}}},"results":[{}]}}]}}"#, vec![result; 100_000].join(","));
    assert!(report.len() > 10_000_000);
    let semgrep = within(20, || parsers::semgrep(&report).unwrap());
    assert_eq!(semgrep.findings.len(), 100_000);
    within(20, || parsers::trivy_config(&report).unwrap());
    within(20, || parsers::gitleaks(&report, false).unwrap());
}

#[test]
fn a_report_of_many_groups_and_vulnerabilities_is_read_in_bounded_time() {
    let groups: Vec<Value> = (0..1500).map(|n| json!({ "ids": [format!("GHSA-{n}")], "aliases": [format!("CVE-{n}")], "max_severity": "7.5" })).collect();
    let vulnerabilities: Vec<Value> = (0..1500)
        .map(
            |n| json!({ "id": format!("GHSA-{n}"), "affected": [{ "package": { "name": "p" }, "ranges": [{ "events": [{ "fixed": format!("1.{n}.0") }] }] }] }),
        )
        .collect();
    let report = json!({ "results": [{ "source": { "path": "Cargo.lock" }, "packages": [{ "package": { "name": "p", "version": "1.0.0" }, "groups": groups, "vulnerabilities": vulnerabilities }] }] });
    let parsed = within(20, || parsers::osv(&report.to_string()).unwrap());
    assert_eq!(parsed.findings.len(), 1500);
    assert_eq!(parsed.findings[1499].package.as_ref().unwrap().fixed_version.as_deref(), Some("1.1499.0"));
}

#[test]
fn a_fixed_version_that_is_not_dotted_numbers_does_not_break_the_choice() {
    let report = json!({ "results": [{ "source": { "path": "x" }, "packages": [{
        "package": { "name": "p", "version": "1" },
        "groups": [{ "ids": ["GHSA-a"] }],
        "vulnerabilities": [{ "id": "GHSA-a", "affected": [{ "package": { "name": "p" }, "ranges": [{ "events": [{ "fixed": "1.2.x" }, { "fixed": "99999999999999999999999.1" }, { "fixed": "" }] }] }] }]
    }] }] });
    let parsed = parsers::osv(&report.to_string()).unwrap();
    assert_eq!(parsed.findings.len(), 1);
}

#[test]
fn a_finding_path_outside_the_repository_is_kept_as_it_was_given_never_made_relative() {
    for (given, kept) in [
        ("../../etc/passwd", "../../etc/passwd"),
        ("/etc/passwd", "/etc/passwd"),
        ("C:\\Windows\\win.ini", "C:/Windows/win.ini"),
        ("file:///etc/shadow", "/etc/shadow"),
        ("/src/../../etc/x", "../../etc/x"),
        ("./a/./b", "a/./b"),
    ] {
        assert_eq!(parsers::relative(given), kept, "{given}");
    }
    assert_eq!(relative_to("C:/ws/../etc", "C:/ws"), None);
    assert_eq!(relative_to("/etc/passwd", "/ws"), None);
    assert_eq!(relative_to("/ws/a/../../b", "/ws"), None);
    // A multibyte character straddling the prefix's end.
    assert_eq!(relative_to("/wsé", "/ws"), None);
    assert_eq!(relative_to("C:/日本語/x", "C:/日"), None);
}

#[test]
fn a_finding_whose_path_climbs_out_of_a_marked_folder_is_not_marked_safe() {
    let lab = repo();
    write(&lab, ".papote/security-allow.json", r#"{"accepted":[{"path":"fixtures/","reason":"test values"}]}"#);
    let mut report = Report {
        findings: ["fixtures/a.txt", "fixtures/../src/secret.rs", "fixtures/..\\src/secret.rs", "fixtures/sub/../../src/x.rs"]
            .iter()
            .enumerate()
            .map(|(n, path)| Issue::found("semgrep", format!("{n:016x}"), IssueKind::Code, (*path).to_owned(), "w".to_owned()))
            .collect(),
        ..Report::default()
    };
    allowlist::apply(&lab.ws(), &mut report);
    let accepted: Vec<bool> = report.findings.iter().map(|f| f.accepted.is_some()).collect();
    assert_eq!(accepted, [true, false, false, false]);
}

#[test]
fn hostile_allowlist_files_are_a_note_and_never_a_panic() {
    let files = [
        "",
        "null",
        "[]",
        "{",
        r#"{"accepted":5}"#,
        r#"{"accepted":[null]}"#,
        r#"{"accepted":[{"reason":5}]}"#,
        r#"{"accepted":[{"reason":"r","path":""}]}"#,
        r#"{"accepted":[{"reason":"r","path":"/"}]}"#,
        r#"{"__proto__":{"accepted":[]},"accepted":[{"reason":"r","id":"__proto__"}]}"#,
    ];
    for text in files {
        let lab = repo();
        write(&lab, ".papote/security-allow.json", text);
        let mut report = Report {
            findings: vec![Issue::found("plugin", "0123456789abcdef".to_owned(), IssueKind::Token, "a.txt".to_owned(), "w".to_owned())],
            ..Report::default()
        };
        allowlist::apply(&lab.ws(), &mut report);
        let _ = allowlist::listing(&lab.ws());
        let _ = allowlist::allow(&lab.ws(), Marking { id: None, path: Some("src/".into()), what: None, reason: "r".into() }, By::Agent);
    }
}

#[test]
fn marking_refuses_ids_paths_and_reasons_built_to_escape() {
    let lab = repo();
    let mark = |id: Option<&str>, path: Option<&str>, reason: &str| {
        allowlist::allow(&lab.ws(), Marking { id: id.map(str::to_owned), path: path.map(str::to_owned), what: None, reason: reason.to_owned() }, By::Agent)
    };
    for path in ["../x", "a/../x", "a\\..\\x", "/etc", "", "  ", "\\\\server\\share"] {
        assert!(mark(None, Some(path), "r").is_err(), "{path:?}");
    }
    for id in ["", "../../x", "__proto__", "0123456789abcdeg", "0123456789ABCDEF0", "\n0123456789abcde"] {
        assert!(mark(Some(id), None, "r").is_err(), "{id:?}");
    }
    assert!(mark(Some("0123456789abcdef"), None, "").is_err());
    assert!(mark(Some("0123456789abcdef"), None, " \n\t").is_err());
    assert!(mark(Some("0123456789abcdef"), None, &"é".repeat(501)).is_err());
    assert!(mark(None, None, "r").is_err());
    // Control characters and bidi marks in a reason are kept as data, in a file that stays valid JSON.
    mark(Some("0123456789abcdef"), None, "ok\u{202e}\u{0}\n\"quoted\"").unwrap();
    assert!(allowlist::read(&lab.ws()).is_ok());
    assert!(allowlist::revoke(&lab.ws(), Unmarking { id: Some("ffffffffffffffff".into()), path: None }).is_err());
    assert!(allowlist::revoke(&lab.ws(), Unmarking { id: None, path: None }).is_err());
}

#[test]
fn redact_and_normalize_are_linear_on_hostile_text() {
    let text = "://@".repeat(200_000);
    within(5, || redact(&text));
    assert_eq!(redact("fatal: https://user:pass@host/x"), "fatal: https://host/x");
    assert_eq!(normalize(&"/".repeat(100_000)), "/");
}

#[test]
fn a_scanner_that_prints_junk_with_a_secret_in_it_leaves_a_note_and_no_secret() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let junk = format!("not json at all {token} {}", "x".repeat(1_000_000));
    let (mut p, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", printed(&junk))]);
    call(&mut p, "scan", json!({ "start": ["gitleaks"] })).unwrap();
    tick(&mut p);
    tick(&mut p);
    let after = call(&mut p, "scan", json!({})).unwrap();
    assert_eq!(scan_state(&after, "gitleaks")["state"], "failed", "{after}");
    let kept = std::fs::read_to_string(lab.ws().join(".git/papote-security/results/gitleaks.json")).unwrap();
    assert!(!kept.contains(&token) && !after.to_string().contains(&token));
    assert!(kept.len() < 100_000, "the kept result holds {} bytes", kept.len());
}

#[test]
fn a_scanner_that_reports_a_hundred_thousand_findings_is_capped() {
    let lab = repo();
    let result = |n: usize| {
        format!(
            r#"{{"ruleId":"r","locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"f{n}.rs"}},"region":{{"startLine":1,"snippet":{{"text":"code {n}"}}}}}}}}]}}"#
        )
    };
    let results: Vec<String> = (0..20_000).map(result).collect();
    let sarif = format!(r#"{{"runs":[{{"tool":{{"driver":{{"rules":[]}}}},"results":[{}]}}]}}"#, results.join(","));
    let (mut p, _) = plugin_with(&lab, json!({ "semgrep": true }), &[("semgrep", printed(&sarif))]);
    call(&mut p, "scan", json!({ "start": ["semgrep"] })).unwrap();
    tick(&mut p);
    tick(&mut p);
    let after = within(30, || call(&mut p, "scan", json!({})).unwrap());
    assert_eq!(after["checksTruncated"], true);
    assert!(after["total"].as_u64().unwrap() <= (crate::jobs::MAX_FINDINGS + 50) as u64);
}

#[test]
fn malformed_tool_calls_are_errors_in_the_result() {
    let lab = repo();
    let (mut p, _) = plugin_with(&lab, json!({}), &[]);
    for (name, arguments) in [
        ("scan", json!({ "start": "gitleaks" })),
        ("scan", json!({ "start": ["__proto__"] })),
        ("scan", json!({ "start": [5] })),
        ("scan", json!({ "start": ["gitleaks"], "x": 1 })),
        ("allow", json!({})),
        ("allow", json!({ "id": 5, "reason": "r" })),
        ("allow", json!({ "path": "../x", "reason": "r" })),
        ("revoke", json!({ "id": ["a"] })),
        ("stop", json!({ "scanners": ["constructor"] })),
        ("allowlist", json!({ "x": 1 })),
        ("__proto__", json!({})),
        ("constructor", json!({})),
    ] {
        let result = call(&mut p, name, arguments.clone());
        assert!(result.is_err(), "{name} {arguments}: {result:?}");
    }
}

#[test]
fn malformed_messages_get_an_error_not_a_panic() {
    let lab = repo();
    let (mut p, _) = plugin_with(&lab, json!({}), &[]);
    let deep = "[".repeat(100_000);
    for message in [
        "",
        "{",
        "null",
        "[]",
        "42",
        "{}",
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":5}"#,
        r#"{"jsonrpc":"2.0","method":"papote/timer"}"#,
        r#"{"jsonrpc":"2.0","method":"papote/timer","params":{"id":5}}"#,
        "\0",
        &deep,
    ] {
        if let Some(answer) = p.handle(message) {
            let answer: Value = serde_json::from_str(&answer).unwrap();
            assert!(answer.get("error").is_some() || answer.get("result").is_some(), "{message:?}: {answer}");
        }
    }
    // A timer for a job that is not there, and settings of the wrong type.
    for params in [json!({ "id": "jobs" }), json!({ "id": "nope" }), json!({}), json!(null)] {
        let message = json!({ "jsonrpc": "2.0", "method": "papote/timer", "params": params });
        assert!(p.handle(&message.to_string()).is_none());
    }
    for settings in [json!(null), json!("x"), json!([]), json!({ "gitleaks": "yes", "docker": 5, "history": null })] {
        let message = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": settings } });
        let _ = p.handle(&message.to_string());
    }
    assert!(call(&mut p, "scan", json!({})).is_ok());
}
