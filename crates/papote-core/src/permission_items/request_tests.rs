//! The tests of [`super`]: a manifest's `permissions` list read as requests, and the older
//! block read and written back.

#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use super::*;
use serde_json::json;

fn list(v: Value) -> Vec<Value> {
    v.as_array().unwrap().clone()
}

fn fault(v: Value) -> String {
    read("tools", &list(v)).unwrap_err()
}

#[test]
fn strings_and_objects_read_as_requests() {
    let got = read(
        "tools",
        &list(json!([
            "capability:run",
            "files.write:${workspace}/.papote/runner",
            { "item": "program:git", "version": ">=2.40", "why": "Reads your repository" },
            { "item": "program:cargo", "optional": true },
            "secret:token",
            "network:https://*.docker.io"
        ])),
    )
    .unwrap();
    let items: Vec<String> = got.iter().map(|r| r.item.to_string()).collect();
    assert_eq!(
        items,
        [
            "capability:run",
            "files.write:${workspace}/.papote/runner",
            "program:git",
            "program:cargo",
            "secret:tools/token",
            "network:https://*.docker.io"
        ]
    );
    assert_eq!(got[2].version.as_deref(), Some(">=2.40"));
    assert_eq!(got[2].why.as_deref(), Some("Reads your repository"));
    assert!(got[3].optional && !got[2].optional);
}

#[test]
fn what_breaks_a_rule_is_refused_with_the_entry_named() {
    assert!(fault(json!(["bogus:x"])).contains("permissions[0]"));
    assert!(fault(json!(["program:a", "secret:*"])).contains("permissions[1]"));
    assert!(fault(json!(["capability:*"])).contains("glob is not allowed"));
    assert!(fault(json!(["files.write:${workspace}/../x"])).contains("`..`"));
    assert!(fault(json!(["program:git", "program:git"])).contains("listed twice"));
    assert!(fault(json!(["tool:git.push"])).contains("not something a plugin requests"));
    assert!(fault(json!(["page:*"])).contains("not something a plugin requests"));
    assert!(fault(json!([{ "item": "network:https://x", "optional": true }])).contains("optional"));
    assert!(fault(json!([{ "item": "network:https://x", "version": ">=1" }])).contains("version"));
    assert!(fault(json!([{ "item": "program:git", "version": "2" }])).contains("permissions[0]"));
    assert!(fault(json!([{ "item": "program:*", "version": ">=1" }])).contains("one program"));
    assert!(fault(json!(["secret:other/token"])).contains("another plugin's"));
    assert!(fault(json!(["secret:tools/a/token"])).contains("not a secret id"));
    assert!(fault(json!([{ "item": "program:git", "extra": 1 }])).contains("extra"));
    assert!(fault(json!([5])).contains("write an item"));
    assert!(fault(json!([{ "item": "program:git", "label": "x" }])).contains("label"));
    assert!(fault(json!(["capability:run.person"])).contains("needs capability:run"));
    assert!(
        read(
            "t",
            &list(json!(["capability:run.person", "capability:run"]))
        )
        .is_ok()
    );
}

#[test]
fn an_account_is_asked_by_provider_with_its_scopes() {
    let got = read(
        "mail",
        &list(json!([
            { "item": "account:google", "scopes": ["gmail.readonly",
                "https://www.googleapis.com/auth/gmail.send"],
              "why": "Reads your mail and sends the replies you approve" },
            { "item": "account:microsoft", "scopes": ["Mail.Read"], "optional": true },
            "account:meta"
        ])),
    )
    .unwrap();
    assert_eq!(got[0].item.to_string(), "account:google");
    assert_eq!(got[0].scopes, ["gmail.readonly", "gmail.send"]);
    assert!(!got[0].optional && got[1].optional);
    assert!(got[2].scopes.is_empty(), "identity only: the base scopes");
    // The older block cannot say an account: it stays in the requests alone.
    let block = block_of("mail", &got, None);
    assert_eq!(block, block_of("mail", &[], None));

    for (bad, says) in [
        (json!(["account:github"]), "no provider \"github\""),
        (
            json!(["account:google/me@gmail.com"]),
            "asks for a provider",
        ),
        (json!(["account:google/*"]), "asks for a provider"),
        (json!(["account:*"]), "asks for a provider"),
        (
            json!([{ "item": "network:https://x", "scopes": ["a"] }]),
            "`scopes` is for an account",
        ),
        (
            json!([{ "item": "account:google", "scopes": ["email", "email"] }]),
            "listed twice",
        ),
        (
            json!([{ "item": "account:google", "scopes": ["a b"] }]),
            "space",
        ),
        (json!(["account:google", "account:google"]), "listed twice"),
    ] {
        let fault = fault(bad.clone());
        assert!(
            fault.contains(says) && fault.contains("permissions["),
            "{bad}: {fault}"
        );
    }
}

#[test]
fn the_older_block_reads_as_requests_and_back() {
    let mut p = Permissions::default();
    p.programs.always = vec!["git>=2.40".into()];
    p.programs.detect = vec!["cargo".into()];
    p.network = vec!["https://crates.io".into()];
    p.secrets = vec![SecretDecl {
        id: "token".into(),
        label: "Token".into(),
        description: "Why.".into(),
    }];
    p.host = vec![HostCapability::Terminal];
    let requests = requests_of("tools", &p);
    let git = requests.iter().find(|r| r.item.target() == "git").unwrap();
    assert_eq!(
        (git.version.as_deref(), git.optional),
        (Some(">=2.40"), false)
    );
    let cargo = requests
        .iter()
        .find(|r| r.item.target() == "cargo")
        .unwrap();
    assert!(cargo.optional);
    let secret = requests
        .iter()
        .find(|r| r.item.kind() == Kind::Secret)
        .unwrap();
    assert_eq!(secret.why.as_deref(), Some("Why."));
    assert_eq!(secret.label.as_deref(), Some("Token"));
    let back = block_of("tools", &requests, None);
    assert_eq!(back.programs, p.programs);
    assert_eq!(back.network, p.network);
    assert_eq!(back.host, p.host);
    assert_eq!(back.secrets[0].id, "token");
    assert_eq!(back.secrets[0].description, "Why.");
    assert_eq!(back.secrets[0].label, "Token");
}

#[test]
fn a_glob_the_block_cannot_say_stays_in_the_requests_only() {
    let requests = read(
        "tools",
        &list(json!([
            "files.read:${workspace}/**/*.md",
            "network:https://*.docker.io",
            "network:https://ghcr.io"
        ])),
    )
    .unwrap();
    let block = block_of("tools", &requests, None);
    assert!(block.files.read.is_empty());
    assert_eq!(block.network, ["https://*.docker.io", "https://ghcr.io"]);
    assert_eq!(requests.len(), 3);
}

#[test]
fn a_network_glob_is_a_leading_wildcard_label_over_a_domain() {
    let ok = read(
        "tools",
        &list(json!([
            "network:https://*.githubusercontent.com",
            "network:https://*.blob.core.windows.net",
            "network:http://*.Example.co.uk:8080"
        ])),
    )
    .unwrap();
    assert_eq!(
        ok[2].item.to_string(),
        "network:http://*.example.co.uk:8080"
    );
    for (bad, says) in [
        ("network:*", "a wildcard entry is"),
        ("network:https://*", "whole first label"),
        ("network:https://a*.example.com", "whole first label"),
        ("network:https://*.com", "two labels"),
        ("network:https://*.co.uk", "public suffix"),
        ("network:https://*.github.io", "public suffix"),
        ("network:tcp://*.example.com:22", "tcp:// takes no wildcard"),
        ("network:https://*.example.com:*", "not a port"),
    ] {
        let fault = fault(json!([bad]));
        assert!(fault.contains(says), "{bad}: {fault}");
    }
}

#[test]
fn a_secret_items_id_is_read_whole_by_every_reader() {
    let nested = Item::parse("secret:tools/a/token").unwrap();
    assert_eq!(nested.secret_id("tools"), Some("a/token"));
    assert_eq!(nested.secret_id("tool"), None);
    assert_eq!(Item::parse("program:git").unwrap().secret_id("tools"), None);
    // The older block keeps the id whole, so its declaration keeps its label.
    let request = Request {
        item: nested,
        version: None,
        why: Some("Why.".into()),
        label: Some("A token".into()),
        optional: false,
        scopes: Vec::new(),
    };
    let block = block_of("tools", &[request], None);
    assert_eq!(block.secrets.len(), 1);
    assert_eq!(block.secrets[0].id, "a/token");
    assert_eq!(block.secrets[0].label, "A token");
}
