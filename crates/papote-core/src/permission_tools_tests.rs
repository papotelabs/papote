//! The tests of [`super`]: a request checked, the gate card's words, an item's standing and
//! the list's input.

#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use super::*;

fn req(plugin: &str, item: &str) -> Result<PermissionRequest, String> {
    parse_request(&json!({ "plugin": plugin, "item": item, "reason": "to pull an image" }))
}

fn account(item: &str, scopes: Value) -> Result<PermissionRequest, String> {
    parse_request(&json!({ "plugin": "mail", "item": item, "scopes": scopes,
        "reason": "to read the invoices" }))
}

#[test]
fn a_request_names_a_plugin_an_item_and_a_reason() {
    let r = req("docker", "network:https://quay.io").unwrap();
    assert_eq!(r.plugin, "docker");
    assert_eq!(r.item.to_string(), "network:https://quay.io");
    assert!(r.scopes.is_empty());
    assert!(
        req("docker", "network:https://*.docker.io")
            .unwrap()
            .item
            .is_glob()
    );
    assert!(parse_request(&json!({ "plugin": "docker", "item": "program:git" })).is_err());
    let blank = json!({ "plugin": "docker", "item": "program:git", "reason": "  " });
    assert!(parse_request(&blank).unwrap_err().contains("reason"));
    let extra = json!({ "plugin": "docker", "item": "program:git", "reason": "x", "y": 1 });
    assert!(parse_request(&extra).is_err());
}

#[test]
fn an_account_is_asked_with_its_scopes() {
    let r = account(
        "account:google",
        json!(["https://www.googleapis.com/auth/gmail.readonly"]),
    )
    .unwrap();
    assert_eq!(r.item.to_string(), "account:google");
    assert_eq!(r.scopes, ["gmail.readonly"]);
    let one = account("account:google/Me@Gmail.com", json!(["email"])).unwrap();
    assert_eq!(one.item.to_string(), "account:google/me@gmail.com");
    assert!(
        account("account:google", json!([])).is_ok(),
        "identity only"
    );
    for (item, scopes, says) in [
        ("account:google/*", json!([]), "one account"),
        ("account:*", json!([]), "one account"),
        ("account:github", json!([]), "no provider"),
        ("account:google", json!(["a", "a"]), "listed twice"),
        (
            "network:https://x.example",
            json!(["a"]),
            "`scopes` is for an account",
        ),
    ] {
        let fault = account(item, scopes).unwrap_err();
        // The fault names an account: assert on a boolean, never format it.
        let said = fault.contains(says);
        assert!(said, "the fault for an account item does not say {says:?}");
    }
    assert!(req("papote", "account:google/me@gmail.com").is_err());
}

#[test]
fn an_item_that_is_not_a_permission_is_refused() {
    assert!(req("docker", "nonsense").is_err());
    assert!(
        req("docker", "tool:git.push")
            .unwrap_err()
            .contains("not something")
    );
    assert!(
        req("docker", "plugin.grant:docker:program:git")
            .unwrap_err()
            .contains("not something")
    );
    assert!(req("Bad Id", "program:git").is_err());
}

#[test]
fn a_network_glob_for_a_plugin_is_a_leading_wildcard_label_as_in_a_manifest() {
    assert!(req("gh", "network:https://*.githubusercontent.com").is_ok());
    assert!(req("gh", "network:https://*.blob.core.windows.net").is_ok());
    for (bad, says) in [
        ("network:*", "a wildcard entry is"),
        ("network:https://*", "whole first label"),
        ("network:https://*.com", "two labels"),
        ("network:https://*.co.uk", "public suffix"),
        ("network:tcp://*.example.com:22", "tcp:// takes no wildcard"),
    ] {
        let fault = req("gh", bad).unwrap_err();
        assert!(fault.contains(says), "{bad}: {fault}");
    }
    // An exact host is read as before.
    assert!(req("gh", "network:https://api.github.com").is_ok());
}

#[test]
fn papote_has_no_permissions_to_ask_for() {
    for item in ["program:cargo", "network:https://crates.io", "program:*"] {
        let refused = req("papote", item).unwrap_err();
        assert_eq!(refused, CORE_JUDGED, "{item}");
    }
    assert!(CORE_JUDGED.contains("Settings › Agents & models › Approval levels"));
}

#[test]
fn a_secret_is_the_plugins_own() {
    assert!(req("git", "secret:git/token").is_ok());
    assert!(req("git", "secret:docker/token").is_err());
}

#[test]
fn the_card_says_what_it_lets_happen_and_the_agents_reason() {
    let r = req("docker", "network:https://quay.io").unwrap();
    let data = confirmation(&r, Size::Small, None);
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some(REQUEST_PERMISSION));
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert!(data.details.contains("quay.io"), "the host is named");
    assert!(
        data.details.contains("> to pull an image"),
        "the reason is quoted"
    );
}

#[test]
fn an_accounts_card_lists_every_scope_in_plain_words_and_where_it_reaches() {
    let r = account(
        "account:google/me@gmail.com",
        json!(["gmail.readonly", "gmail.send"]),
    )
    .unwrap();
    let data = confirmation(&r, Size::Large, None);
    let d = &data.details;
    for words in [
        "**Uses your Google account `me@gmail.com`** (large permission",
        "**read your email** (large)",
        "**send email as you** (large)",
        "all of these or none",
        "never sees your password or tokens",
        "gmail.googleapis.com",
        "> to read the invoices",
    ] {
        assert!(d.contains(words), "the card lacks {words}");
    }
    assert!(
        data.choices.is_empty() && data.host.is_none(),
        "Allow or Deny only"
    );
    let text = granted_text(&r, true, true);
    assert!(
        text.contains("gmail.readonly, gmail.send"),
        "the scopes are listed"
    );
}

#[test]
fn the_card_names_the_grant_for_the_plugin_with_its_size_and_reason() {
    let r = req("demo", "program:powershell").unwrap();
    let data = confirmation(&r, Size::Large, Some("Demo"));
    assert_eq!(data.action, "Add a permission to Demo");
    let grant = data.grant.unwrap();
    assert_eq!(grant.plugin, "demo");
    assert_eq!(grant.plugin_name.as_deref(), Some("Demo"));
    assert_eq!(grant.item, "program:powershell");
    assert_eq!(grant.says, r.item.words());
    assert_eq!(grant.size, Size::Large);
    assert_eq!(grant.reason, "to pull an image");
    // Without a name from a manifest, the id stands in.
    let bare = confirmation(&r, Size::Large, None);
    assert_eq!(bare.action, "Add a permission to demo");
    assert_eq!(bare.grant.unwrap().plugin_name, None);
}

#[test]
fn an_accounts_grant_says_its_scopes_and_the_plugins_reason() {
    let r = account("account:google/me@gmail.com", json!(["gmail.readonly"])).unwrap();
    let data = plugin_account_confirmation(&r, Size::Large, "Mail");
    assert_eq!(data.source, ConfirmSource::Plugin);
    assert_eq!(data.action, "Add a permission to Mail");
    assert!(data.account_card);
    let grant = data.grant.unwrap();
    assert_eq!(grant.plugin, "mail");
    assert_eq!(grant.plugin_name.as_deref(), Some("Mail"));
    assert_eq!(grant.item, "account:google/me@gmail.com");
    // The words come from an account's confirmation: assert on a boolean, never format them.
    let says_scope = grant.says.contains("read your email");
    assert!(says_scope, "the grant does not say it reads the email");
    assert_eq!(grant.reason, "to read the invoices");
}

#[test]
fn the_grant_on_the_wire_is_camel_case_and_lowercase_sized() {
    let r = req("demo", "program:git").unwrap();
    let wire = serde_json::to_value(confirmation(&r, Size::Medium, None)).unwrap();
    let grant = &wire["grant"];
    assert_eq!(grant["plugin"], "demo");
    assert!(grant.get("pluginName").is_none(), "absent when unknown");
    assert_eq!(grant["item"], "program:git");
    assert_eq!(grant["size"], "medium");
    assert_eq!(grant["reason"], "to pull an image");
    let named = serde_json::to_value(confirmation(&r, Size::Medium, Some("Demo"))).unwrap();
    assert_eq!(named["grant"]["pluginName"], "Demo");
    let back: ConfirmationData = serde_json::from_value(named).unwrap();
    assert_eq!(back.grant.unwrap().plugin_name.as_deref(), Some("Demo"));
}

#[test]
fn an_item_stands_against_the_lists_as_an_access_does() {
    let item = |t: &str| Item::parse(t).unwrap();
    let granted = [item("network:https://*.docker.io"), item("program:git")];
    let blocked = [item("network:https://evil.docker.io")];
    let at = |t: &str| standing(&item(t), &granted, &blocked);
    assert_eq!(at("program:git"), Standing::Granted);
    assert_eq!(at("program:cargo"), Standing::Open);
    assert_eq!(at("network:https://hub.docker.io"), Standing::Granted);
    assert_eq!(at("network:https://evil.docker.io"), Standing::Blocked);
    assert_eq!(at("network:https://*.docker.io"), Standing::Granted);
    assert_eq!(at("network:https://*.example.org"), Standing::Open);
    assert_eq!(
        standing(&item("program:*"), &granted, &[item("program:*")]),
        Standing::Blocked
    );
}

#[test]
fn the_list_takes_no_other_key() {
    assert_eq!(parse_list(&json!({})).unwrap(), None);
    assert_eq!(parse_list(&Value::Null).unwrap(), None);
    assert_eq!(
        parse_list(&json!({ "plugin": "papote" }))
            .unwrap()
            .as_deref(),
        Some("papote")
    );
    assert!(parse_list(&json!({ "x": 1 })).is_err());
}

#[test]
fn the_list_reports_an_accounts_scopes_and_their_size() {
    let me = Item::parse("account:google/me@gmail.com").unwrap();
    let owners = [OwnerLists {
        owner: "mail".into(),
        granted: vec![Listed {
            item: me,
            origin: None,
            scopes: vec!["gmail.readonly".into()],
        }],
        blocked: Vec::new(),
    }];
    let level = ApprovalLevel {
        id: "plain".into(),
        name: "Plain".into(),
        description: String::new(),
        rules: Vec::new(),
        everything_else: crate::permission_items::State::Ask,
    };
    let text = listing(&owners, (&level, &[]), &RiskSizes::shipped()).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let entry = &v["permissions"][0]["granted"][0];
    assert_eq!(entry["scopes"], json!(["gmail.readonly"]));
    assert_eq!(entry["size"], "large");
    assert_eq!(
        entry["says"],
        "Uses your Google account `me@gmail.com` to: read your email"
    );
}
