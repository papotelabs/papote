//! The provider catalogue (design: Connected accounts › 2): the outside services an account can
//! be connected to, as data built into Papote, with no IO. Each entry says where the browser
//! signs in, where tokens are got, renewed and revoked, how the person is identified, which
//! scopes exist and in what words a card shows them, and which API hosts a token may be sent to.
//!
//! Endpoints are fixed per provider: nothing the person, an agent or a plugin types can point
//! a sign-in elsewhere. Providers the person defines come later, behind the same type.
//!
//! **Client ids.** [`Provider::shipped_client`] is where Papote's own client goes once the
//! apps are registered (open question 2 of the design); every entry leaves it empty for now,
//! so connecting needs the person's own client id ([`super::OwnClient`]).

use super::id::ProviderId;
use crate::oauth::ClientAuth;
use crate::permission_items::Size;

/// Meta's Graph API version, in every Meta address. A version lives about two years: bump it
/// before it is retired.
pub const META_GRAPH_VERSION: &str = "v23.0";

/// How many days before a token that cannot be renewed expires its account says so.
pub const EXPIRES_SOON_DAYS: i64 = 7;

/// One provider of the catalogue.
#[derive(Debug)]
pub struct Provider {
    /// `google`, `microsoft`, `meta`: `[a-z0-9-]+`, the first part of an `account:` item.
    pub id: &'static str,
    /// The name shown: `Google`.
    pub name: &'static str,
    /// The authorization endpoint the browser opens. `https` only.
    pub authorize: &'static str,
    /// Where the code is exchanged and the tokens renewed.
    pub token: &'static str,
    /// How the person's grant is withdrawn at the provider on sign-out.
    pub revoke: Revoke,
    /// Who signed in: the endpoint called with the token just received, and its fields.
    pub identity: IdentitySpec,
    /// The issuer, for the RFC 9207 `iss` check; `None`: not checked.
    pub issuer: Option<&'static str>,
    /// Whether the provider promises `iss` in its callback.
    pub iss_in_response: bool,
    /// Whether the token endpoint wants a client secret.
    pub client_auth: ClientAuth,
    /// Papote's own client for the provider; `None` until one ships.
    pub shipped_client: Option<ShippedClient>,
    /// Asked at every sign-in: identity and offline access.
    pub base_scopes: &'static [&'static str],
    /// The scopes a plugin may ask by short name, with the card's words and their size.
    pub scopes: &'static [ScopeInfo],
    /// More authorize parameters, at every sign-in.
    pub extra_authorize: &'static [(&'static str, &'static str)],
    /// More authorize parameters when the sign-in asks scopes the account has not got.
    pub extra_more_scopes: &'static [(&'static str, &'static str)],
    /// Whether a reconnect sends `login_hint=<email>`, so the browser offers that account.
    pub login_hint: bool,
    /// The only hosts a token of this provider is ever sent to (design § 5.4).
    pub api_hosts: &'static [&'static str],
    /// How an access token is renewed.
    pub refresh: RefreshKind,
    /// Where the person removes Papote's access themselves, when the provider has no revoke
    /// Papote can call.
    pub consent_page: Option<&'static str>,
}

/// How a provider's grant is withdrawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revoke {
    /// RFC 7009 at this address, with the refresh token (else the access token).
    Rfc7009(&'static str),
    /// Meta: `DELETE` this address (`/me/permissions`) with the access token.
    MetaPermissions(&'static str),
    /// No revoke per app: the account is removed here, and the person is shown
    /// [`Provider::consent_page`].
    None,
}

/// The identity endpoint and how its answer is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentitySpec {
    /// `GET` with `Authorization: Bearer <access token>`.
    pub url: &'static str,
    /// The field of the provider's user id: the account's subject, which never changes.
    pub subject: &'static str,
    /// The fields that may hold the email, first found first.
    pub emails: &'static [&'static str],
    /// The field of the person's name.
    pub name: &'static str,
    /// Whether the email found is verified.
    pub verified: EmailCheck,
}

/// How a provider says its email is verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailCheck {
    /// A boolean field of the answer (`email_verified`).
    Field(&'static str),
    /// The provider only gives an address the person signs in with or has confirmed.
    Provider,
}

/// Papote's own client for a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShippedClient {
    /// The client id.
    pub id: &'static str,
    /// A secret the provider documents as not confidential for an installed app (Google's
    /// Desktop client), so it may ship in the binary; `None` for a public client.
    pub secret: Option<&'static str>,
}

/// A scope a plugin may ask by its short name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeInfo {
    /// The name a manifest writes: `gmail.readonly`.
    pub short: &'static str,
    /// The value sent to the provider.
    pub value: &'static str,
    /// What it lets a plugin do, in the card's words: `read your email`.
    pub words: &'static str,
    /// Its risk size; a scope the catalogue does not list is large.
    pub size: Size,
}

/// How an access token is renewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshKind {
    /// With the refresh token, possibly rotated at each renewal.
    RefreshToken,
    /// Never: the code's token is swapped once for a long-lived one (Meta, ~60 days), then the
    /// person signs in again. The account says *expires soon* [`EXPIRES_SOON_DAYS`] before.
    LongLived,
}

impl Provider {
    /// The provider's id, typed.
    pub fn provider_id(&self) -> ProviderId {
        ProviderId::from_static(self.id)
    }

    /// The scope of `name`: a short name of the catalogue, or a value written in full.
    pub fn scope(&self, name: &str) -> Option<&'static ScopeInfo> {
        self.scopes
            .iter()
            .find(|s| s.short == name || s.value == name)
    }

    /// The value sent for `name`: the catalogue's for a short name, else `name` as written.
    pub fn scope_value<'a>(&self, name: &'a str) -> &'a str {
        self.scope(name).map_or(name, |s| s.value)
    }

    /// The size of `name` (design § 5.2): the catalogue's, large for a scope it does not list.
    pub fn scope_size(&self, name: &str) -> Size {
        self.scope(name).map_or(Size::Large, |s| s.size)
    }

    /// Whether `granted`, as a token reply names it, covers `asked` (a value). Providers write
    /// a scope back in another form (Microsoft `https://graph.microsoft.com/Mail.Read` for
    /// `Mail.Read`, any case): the same value, or one ending in `/<asked>`, ignoring case.
    pub fn grants(granted: &[String], asked: &str) -> bool {
        granted.iter().any(|g| {
            if g.eq_ignore_ascii_case(asked) {
                return true;
            }
            // Bytes, never `str` slices: a scope a provider returns may hold non-ASCII text,
            // and slicing it off a character boundary would panic.
            let (g, a) = (g.as_bytes(), asked.as_bytes());
            g.len() > a.len()
                && g[g.len() - a.len()..].eq_ignore_ascii_case(a)
                && g[g.len() - a.len() - 1] == b'/'
        })
    }

    /// Whether a token of this provider may be sent to `host`: exactly one of its API hosts.
    pub fn allows_host(&self, host: &str) -> bool {
        self.api_hosts.iter().any(|h| h.eq_ignore_ascii_case(host))
    }
}

/// Every provider, in the order Settings lists them.
pub fn providers() -> &'static [Provider] {
    &CATALOGUE
}

/// The provider `id`; `None` for one the catalogue does not have.
pub fn provider(id: &str) -> Option<&'static Provider> {
    CATALOGUE.iter().find(|p| p.id == id)
}

const fn scope(
    short: &'static str,
    value: &'static str,
    words: &'static str,
    size: Size,
) -> ScopeInfo {
    ScopeInfo {
        short,
        value,
        words,
        size,
    }
}

const GOOGLE_SCOPES: [ScopeInfo; 10] = [
    scope("openid", "openid", "know who you are", Size::Small),
    scope("email", "email", "see your email address", Size::Small),
    scope(
        "profile",
        "profile",
        "see your name and picture",
        Size::Small,
    ),
    scope(
        "gmail.readonly",
        "https://www.googleapis.com/auth/gmail.readonly",
        "read your email",
        Size::Large,
    ),
    scope(
        "gmail.send",
        "https://www.googleapis.com/auth/gmail.send",
        "send email as you",
        Size::Large,
    ),
    scope(
        "gmail.compose",
        "https://www.googleapis.com/auth/gmail.compose",
        "write drafts and send email as you",
        Size::Large,
    ),
    scope(
        "gmail.modify",
        "https://www.googleapis.com/auth/gmail.modify",
        "read, label, move and send your email",
        Size::Large,
    ),
    scope(
        "calendar.readonly",
        "https://www.googleapis.com/auth/calendar.readonly",
        "see your calendars and events",
        Size::Medium,
    ),
    scope(
        "calendar.events",
        "https://www.googleapis.com/auth/calendar.events",
        "add, change and delete your calendar events",
        Size::Large,
    ),
    scope(
        "contacts.readonly",
        "https://www.googleapis.com/auth/contacts.readonly",
        "see your contacts",
        Size::Medium,
    ),
];

const MICROSOFT_SCOPES: [ScopeInfo; 11] = [
    scope("openid", "openid", "know who you are", Size::Small),
    scope("email", "email", "see your email address", Size::Small),
    scope("profile", "profile", "see your name", Size::Small),
    scope(
        "offline_access",
        "offline_access",
        "stay signed in",
        Size::Small,
    ),
    scope("User.Read", "User.Read", "see your profile", Size::Small),
    scope("Mail.Read", "Mail.Read", "read your email", Size::Large),
    scope(
        "Mail.ReadWrite",
        "Mail.ReadWrite",
        "read, change and delete your email",
        Size::Large,
    ),
    scope("Mail.Send", "Mail.Send", "send email as you", Size::Large),
    scope(
        "Calendars.Read",
        "Calendars.Read",
        "see your calendars and events",
        Size::Medium,
    ),
    scope(
        "Calendars.ReadWrite",
        "Calendars.ReadWrite",
        "add, change and delete your calendar events",
        Size::Large,
    ),
    scope(
        "Contacts.Read",
        "Contacts.Read",
        "see your contacts",
        Size::Medium,
    ),
];

const META_SCOPES: [ScopeInfo; 7] = [
    scope(
        "public_profile",
        "public_profile",
        "see your public profile",
        Size::Small,
    ),
    scope("email", "email", "see your email address", Size::Small),
    scope(
        "pages_show_list",
        "pages_show_list",
        "see the Pages you manage",
        Size::Medium,
    ),
    scope(
        "pages_read_engagement",
        "pages_read_engagement",
        "read your Pages' posts and comments",
        Size::Medium,
    ),
    scope(
        "pages_manage_posts",
        "pages_manage_posts",
        "publish and delete posts on your Pages",
        Size::Large,
    ),
    scope(
        "instagram_basic",
        "instagram_basic",
        "see your Instagram profile and media",
        Size::Medium,
    ),
    scope(
        "instagram_content_publish",
        "instagram_content_publish",
        "publish on your Instagram account",
        Size::Large,
    ),
];

static CATALOGUE: [Provider; 3] = [
    Provider {
        id: "google",
        name: "Google",
        authorize: "https://accounts.google.com/o/oauth2/v2/auth",
        token: "https://oauth2.googleapis.com/token",
        revoke: Revoke::Rfc7009("https://oauth2.googleapis.com/revoke"),
        identity: IdentitySpec {
            url: "https://openidconnect.googleapis.com/v1/userinfo",
            subject: "sub",
            emails: &["email"],
            name: "name",
            verified: EmailCheck::Field("email_verified"),
        },
        issuer: None,
        iss_in_response: false,
        // The Desktop client's secret is required at the token endpoint.
        client_auth: ClientAuth::SecretPost,
        shipped_client: None,
        base_scopes: &["openid", "email", "profile"],
        scopes: &GOOGLE_SCOPES,
        extra_authorize: &[
            ("access_type", "offline"),
            ("include_granted_scopes", "true"),
            ("prompt", "consent select_account"),
        ],
        extra_more_scopes: &[],
        login_hint: true,
        api_hosts: &[
            "www.googleapis.com",
            "gmail.googleapis.com",
            "people.googleapis.com",
        ],
        refresh: RefreshKind::RefreshToken,
        consent_page: Some("https://myaccount.google.com/connections"),
    },
    Provider {
        id: "microsoft",
        name: "Microsoft",
        authorize: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        revoke: Revoke::None,
        identity: IdentitySpec {
            url: "https://graph.microsoft.com/v1.0/me",
            subject: "id",
            emails: &["mail", "userPrincipalName"],
            name: "displayName",
            verified: EmailCheck::Provider,
        },
        // The issuer of `common` depends on the tenant: not checked.
        issuer: None,
        iss_in_response: false,
        client_auth: ClientAuth::None,
        shipped_client: None,
        base_scopes: &["openid", "profile", "email", "offline_access", "User.Read"],
        scopes: &MICROSOFT_SCOPES,
        extra_authorize: &[("prompt", "select_account")],
        extra_more_scopes: &[],
        login_hint: true,
        api_hosts: &["graph.microsoft.com"],
        refresh: RefreshKind::RefreshToken,
        consent_page: Some(
            "https://myapplications.microsoft.com (work or school account) or \
             https://account.live.com/consent/Manage (personal account)",
        ),
    },
    Provider {
        id: "meta",
        name: "Meta",
        authorize: "https://www.facebook.com/v23.0/dialog/oauth",
        token: "https://graph.facebook.com/v23.0/oauth/access_token",
        revoke: Revoke::MetaPermissions("https://graph.facebook.com/v23.0/me/permissions"),
        identity: IdentitySpec {
            url: "https://graph.facebook.com/v23.0/me?fields=id,name,email",
            subject: "id",
            emails: &["email"],
            name: "name",
            verified: EmailCheck::Provider,
        },
        issuer: None,
        iss_in_response: false,
        // The app secret: Papote cannot ship it, so Meta needs the person's own app.
        client_auth: ClientAuth::SecretPost,
        shipped_client: None,
        base_scopes: &["public_profile", "email"],
        scopes: &META_SCOPES,
        extra_authorize: &[],
        extra_more_scopes: &[("auth_type", "rerequest")],
        login_hint: false,
        api_hosts: &["graph.facebook.com", "graph.instagram.com"],
        refresh: RefreshKind::LongLived,
        consent_page: Some("https://www.facebook.com/settings?tab=business_tools"),
    },
];

#[cfg(test)]
mod tests {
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
        }
        assert!(provider("google").is_some() && provider("github").is_none());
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
}
