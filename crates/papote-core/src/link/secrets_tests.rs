use super::*;
use crate::fakes::block_on;
use crate::link::fake_secrets::FakeLinkSecrets;

fn acme(auth: LinkAuth) -> Link {
    let mut link = Link::new(
        LinkId::parse("acme").unwrap(),
        "Acme".into(),
        "https://mcp.acme.example/mcp".into(),
        auth,
    );
    if auth == LinkAuth::Header {
        link.header_name = Some("X-Api-Key".into());
    }
    link
}

fn read(secrets: &FakeLinkSecrets, link: &Link) -> Result<Option<Credential>, LinkError> {
    block_on(credential(
        secrets,
        &link.id,
        link.auth,
        link.header_name.as_deref(),
    ))
}

#[test]
fn keys_name_the_mcp_owner() {
    let id = LinkId::parse("acme").unwrap();
    assert_eq!(
        secret_key(&id, LinkSecret::Token).to_string(),
        "secret:mcp/acme.token"
    );
    assert_eq!(
        secret_key(&id, LinkSecret::Header).to_string(),
        "secret:mcp/acme.header"
    );
    let key = SecretKey::parse("secret:mcp/acme.header").unwrap();
    assert_eq!(link_secret_of(&id, &key), Some(LinkSecret::Header));
    let other = LinkId::parse("acme-two").unwrap();
    assert_eq!(link_secret_of(&other, &key), None);
    let plugin = SecretKey::parse("secret:github/acme.header").unwrap();
    assert_eq!(link_secret_of(&id, &plugin), None);
}

#[test]
fn each_kind_reads_its_own_secret() {
    let secrets = FakeLinkSecrets::default();
    let bearer = acme(LinkAuth::Bearer);
    let header = acme(LinkAuth::Header);
    assert_eq!(read(&secrets, &acme(LinkAuth::None)), Ok(None));
    assert_eq!(
        read(&secrets, &acme(LinkAuth::OAuth)),
        Err(LinkError::NeedsSignIn(NOT_SIGNED_IN.into()))
    );
    assert!(matches!(
        read(&secrets, &bearer),
        Err(LinkError::NeedsSignIn(_))
    ));
    block_on(set_credential(&secrets, &bearer, &SecretText::new("tok-1"))).unwrap();
    let sent = read(&secrets, &bearer).unwrap().unwrap();
    assert_eq!(sent.name, "Authorization");
    assert_eq!(sent.value.expose(), "Bearer tok-1");
    assert!(!format!("{sent:?}").contains("tok-1"), "never printed");
    assert!(matches!(
        read(&secrets, &header),
        Err(LinkError::NeedsSignIn(_))
    ));
    block_on(set_credential(&secrets, &header, &SecretText::new("key 2"))).unwrap();
    let sent = read(&secrets, &header).unwrap().unwrap();
    assert_eq!(
        (sent.name.as_str(), sent.value.expose()),
        ("X-Api-Key", "key 2")
    );
}

#[test]
fn a_credential_must_be_a_header_value() {
    let secrets = FakeLinkSecrets::default();
    let bearer = acme(LinkAuth::Bearer);
    for bad in ["", "  ", "a\nb", "é-token", "tab\there"] {
        let e = block_on(set_credential(&secrets, &bearer, &SecretText::new(bad))).unwrap_err();
        assert!(
            matches!(
                e,
                LinkError::InvalidField {
                    field: LinkField::Secret,
                    ..
                }
            ),
            "{bad:?}"
        );
        assert!(
            bad.trim().is_empty() || !e.to_string().contains(bad),
            "never quoted"
        );
    }
    let none = acme(LinkAuth::None);
    let e = block_on(set_credential(&secrets, &none, &SecretText::new("x"))).unwrap_err();
    assert!(matches!(
        e,
        LinkError::InvalidField {
            field: LinkField::Secret,
            ..
        }
    ));
    assert!(block_on(secrets.which_set(&bearer.id)).unwrap().is_empty());
}

#[test]
fn a_locked_store_is_said_in_the_stores_words() {
    let secrets = FakeLinkSecrets::default();
    let bearer = acme(LinkAuth::Bearer);
    block_on(set_credential(&secrets, &bearer, &SecretText::new("tok-1"))).unwrap();
    secrets.set_locked(true);
    let e = read(&secrets, &bearer).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert_eq!(
        e.to_string(),
        crate::secret_store::SecretStoreError::Locked.to_string()
    );
    assert_eq!(
        read(&secrets, &acme(LinkAuth::None)),
        Ok(None),
        "none reads nothing"
    );
}

#[test]
fn stored_values_are_hidden_from_words() {
    let hidden = [
        SecretText::new("tok-123456"),
        SecretText::new("tok-123456789"),
        SecretText::new("short"),
    ];
    let words = "refused tok-123456789 and tok-123456, not short";
    assert_eq!(
        hide_secrets(words, &hidden),
        format!("refused {HIDDEN} and {HIDDEN}, not short")
    );
    assert_eq!(
        hide_secrets("the key was tok-1234…", &hidden),
        format!("the key was {HIDDEN}…"),
        "a value cut at the end"
    );
    assert_eq!(
        hide_secrets("tok-1…", &hidden),
        "tok-1…",
        "too short a beginning"
    );
    assert_eq!(hide_secrets("nothing here", &[]), "nothing here");
}

#[test]
fn an_oauth_link_sends_its_access_token() {
    use crate::link::oauth::{OAuthTokens, save_tokens};
    let secrets = FakeLinkSecrets::default();
    let link = acme(LinkAuth::OAuth);
    let tokens = OAuthTokens {
        access_token: SecretText::new("at-0123456789"),
        refresh_token: None,
        expires_at: None,
        scopes: Vec::new(),
        scopes_wanted: Vec::new(),
        issuer: "https://auth.example".into(),
        token_endpoint: "https://auth.example/token".into(),
        client_id: "papote".into(),
        resource: Some("https://mcp.acme.example/mcp".into()),
        subject: None,
        client: None,
        client_auth: Default::default(),
    };
    block_on(save_tokens(&secrets, &link.id, &tokens)).unwrap();
    let sent = read(&secrets, &link).unwrap().unwrap();
    assert_eq!(
        (sent.name.as_str(), sent.value.expose()),
        ("Authorization", "Bearer at-0123456789")
    );
    let corrupt = SecretText::new("not json");
    block_on(secrets.put(&link.id, LinkSecret::OAuth, Some(&corrupt))).unwrap();
    assert!(matches!(
        read(&secrets, &link),
        Err(LinkError::NeedsSignIn(_))
    ));
}
