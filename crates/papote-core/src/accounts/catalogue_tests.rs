//! The catalogue's entries: well formed, scopes named short or full, a token sent only to its
//! API hosts, and which providers narrow a token to a grant's scopes.

use super::*;

#[test]
fn every_entry_is_https_and_well_formed() {
    for p in providers() {
        assert!(ProviderId::parse(p.id).is_ok(), "{}", p.id);
        let mut addresses = vec![p.authorize, p.token, p.identity.url];
        match p.revoke {
            Revoke::Rfc7009(u) | Revoke::MetaPermissions(u) => addresses.push(u),
            Revoke::None => assert!(p.consent_page.is_some(), "{}", p.id),
        }
        for a in addresses {
            let url = url::Url::parse(a).unwrap();
            assert_eq!(url.scheme(), "https", "{a}");
        }
        for base in p.base_scopes {
            assert_eq!(p.scope_size(base), Size::Small, "{} {base}", p.id);
        }
        assert!(!p.api_hosts.is_empty());
        assert_eq!(p.shipped_client, None, "no client ships yet");
        if p.id == "meta" {
            for a in [p.authorize, p.token, p.identity.url] {
                assert!(a.contains(META_GRAPH_VERSION), "{a}");
            }
        }
        // Narrowing is a refresh with fewer scopes: only a provider that renews can.
        assert!(
            !p.narrows || p.refresh == RefreshKind::RefreshToken,
            "{}",
            p.id
        );
    }
    assert!(provider("google").is_some() && provider("github").is_none());
    let narrows = |id: &str| provider(id).unwrap().narrows;
    assert!(narrows("google") && !narrows("microsoft") && !narrows("meta"));
    let ms = provider("microsoft").unwrap();
    assert_eq!(
        ms.identity.verified,
        EmailCheck::Claimed,
        "the tenant sets it"
    );
}

#[test]
fn scopes_are_named_short_or_full_and_unknown_ones_are_large() {
    let google = provider("google").unwrap();
    assert_eq!(
        google.scope_value("gmail.send"),
        "https://www.googleapis.com/auth/gmail.send"
    );
    assert_eq!(google.scope_size("gmail.readonly"), Size::Large);
    assert_eq!(google.scope_size("calendar.readonly"), Size::Medium);
    let full = "https://www.googleapis.com/auth/gmail.send";
    assert_eq!(google.scope(full).unwrap().short, "gmail.send");
    assert_eq!(
        google.scope_value("https://x.example/other"),
        "https://x.example/other"
    );
    assert_eq!(google.scope_size("https://x.example/other"), Size::Large);
}

#[test]
fn a_scope_written_back_in_another_form_is_granted() {
    let granted = vec![
        "https://graph.microsoft.com/Mail.Read".to_owned(),
        "user.read".to_owned(),
    ];
    assert!(Provider::grants(&granted, "Mail.Read"));
    assert!(Provider::grants(&granted, "User.Read"));
    assert!(!Provider::grants(&granted, "Mail.Send"));
    assert!(!Provider::grants(&["xMail.Read".to_owned()], "Mail.Read"));
}

#[test]
fn a_token_goes_only_to_its_api_hosts() {
    let google = provider("google").unwrap();
    assert!(google.allows_host("gmail.googleapis.com"));
    assert!(!google.allows_host("evil.googleapis.com.example"));
    assert!(!google.allows_host("graph.microsoft.com"));
}
