#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use super::*;

#[test]
fn a_reference_names_one_account_of_a_provider_papote_has() {
    let me = AccountReference::parse("account:Google/Me@Gmail.com").unwrap();
    assert_eq!(me.target(), "google/me@gmail.com");
    assert_eq!(me.key(), "me@gmail.com");
    assert_eq!(me.provider().id, "google");
    assert_eq!(me.item().to_string(), "account:google/me@gmail.com");
    // The target alone reads the same.
    assert_eq!(AccountReference::parse("google/me@gmail.com").unwrap(), me);
    for bad in [
        "account:google",
        "account:google/*",
        "account:*",
        "account:github/me",
        "account:google/a/b",
        "account:",
        "secret:git/token",
    ] {
        let refused = AccountReference::parse(bad).unwrap_err();
        assert!(matches!(refused, AccountRefusal::Malformed(_)), "{bad}");
        assert_eq!(refused.code(), "account-missing", "{bad}");
    }
}

#[test]
fn a_token_goes_only_over_tls_to_exactly_an_api_host_on_443() {
    let me = AccountReference::parse("account:google/me@gmail.com").unwrap();
    assert!(me.check_host(true, "gmail.googleapis.com", 443).is_ok());
    assert!(me.check_host(true, "GMAIL.googleapis.com.", 443).is_ok());
    for (tls, host, port) in [
        (false, "gmail.googleapis.com", 80),
        (false, "127.0.0.1", 80),
        (false, "localhost", 8080),
        (true, "evil.example", 443),
        (true, "gmail.googleapis.com.evil.example", 443),
        (true, "x.gmail.googleapis.com", 443),
        (true, "googleapis.com", 443),
        (true, "gmail.googleapis.com", 8443),
        (true, "graph.microsoft.com", 443),
    ] {
        let refused = me.check_host(tls, host, port).unwrap_err();
        assert_eq!(refused.code(), "host-not-allowed", "{host}:{port}");
        assert!(refused.sentence().contains("nothing was sent"), "{refused}");
    }
}

#[test]
fn each_refusal_ends_with_its_code() {
    let cases = [
        (
            AccountRefusal::NotGranted("google/me".into()),
            "account-not-granted",
        ),
        (
            AccountRefusal::Missing("google/me".into()),
            "account-missing",
        ),
        (
            AccountRefusal::NeedsSignIn {
                target: "google/me".into(),
                words: "reconnect it".into(),
            },
            "needs-sign-in",
        ),
        (
            AccountRefusal::MissingScopes {
                target: "google/me".into(),
                scopes: vec!["gmail.send".into(), "gmail.readonly".into()],
            },
            "missing-scopes: gmail.send gmail.readonly",
        ),
        (AccountRefusal::StoreLocked, "store-locked"),
        (AccountRefusal::Unavailable("later".into()), "unavailable"),
    ];
    for (refusal, code) in cases {
        let sentence = refusal.sentence();
        assert!(sentence.ends_with(&format!("; {code}")), "{sentence}");
        assert_eq!(refusal_code(&sentence), Some(code));
        let prefixed = format!("refused by the Papote sandbox: {sentence}");
        assert_eq!(refusal_code(&prefixed), Some(code));
    }
    assert_eq!(refusal_code("the core is stopping"), None);
    assert_eq!(refusal_code("a; b"), None);
}

#[test]
fn a_token_answer_never_prints_its_token() {
    let answer = AccountTokenAnswer {
        token: "test-token-not-a-secret".into(),
        expires_at: Some(Timestamp(5)),
    };
    let shown = format!("{answer:?}");
    assert!(
        !shown.contains("not-a-secret") && shown.contains("hidden"),
        "the debug form hides the token"
    );
    let json = serde_json::to_value(&answer).unwrap();
    assert_eq!(json["expiresAt"], 5);
}

#[test]
fn a_status_as_a_plugin_reads_it() {
    assert_eq!(
        PluginAccountStatus::from(None),
        PluginAccountStatus::Missing
    );
    assert_eq!(
        PluginAccountStatus::from(Some(AccountStatus::NeedsSignIn)),
        PluginAccountStatus::NeedsSignIn
    );
    let changed = AccountChangedParams {
        account: "google/me@gmail.com".into(),
        status: PluginAccountStatus::Missing,
    };
    assert_eq!(
        serde_json::to_value(changed).unwrap(),
        serde_json::json!({ "account": "google/me@gmail.com", "status": "missing" })
    );
}
