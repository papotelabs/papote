//! A plugin's secrets (wiki: Secrets; Plugin sandbox › `papote:secrets`).
//!
//! As built (2026-12-10): a native (power) plugin's backend sends [`SECRET_READ`] itself and
//! gets the same answers and refusals as a runner, each read logged in Activity by the host;
//! every running plugin process is sent [`SECRET_CHANGED`] when one of its declared secrets is
//! set or cleared.
//!
//! A plugin declares its secrets in `permissions.secrets`. Its runner resolves a reference
//! `secret:<plugin id>/<secret id>` written as a `wasi:http` header value or a program's `env`
//! value, so the component never holds the value, and serves `papote:plugin/secrets.read` for
//! the code that needs the value itself. A header value may also hold the reference after one
//! authentication scheme word, `Bearer secret:<plugin id>/<secret id>` ([`header_reference`]).
//! Either way the runner asks the core for the value, one request [`SECRET_READ`] per use,
//! which the core answers from its [`SecretSource`] and logs (the wiki's proposed way; the
//! values are never handed over in bulk).
//!
//! A reference to a secret the plugin did not declare, or to another plugin's, is refused
//! before anything is asked ([`check_reference`]); the core checks the declaration again when
//! it answers, from the recorded grant.

use super::names::PluginId;
use crate::ids::WorkspaceSlug;
use async_trait::async_trait;

/// The request a plugin's process sends the core for one secret's value: params
/// `{ "id": <secret id> }`, result `{ "value": <text> }`. A wasm plugin's runner sends it for
/// its component; a native (power) plugin's backend sends it itself, at the call that needs
/// the value, and should not keep it. Either way the host answers it with the same rules
/// (`papote-plugin-host/src/requests_secret.rs`).
pub const SECRET_READ: &str = "secret.read";

/// The notification the core sends a running plugin process when one of its declared secrets
/// was given a value or cleared through `secrets.set` / `secrets.clear`: params
/// [`SecretChangedParams`], never the value. A process not running gets nothing: it reads the
/// secret at its next call. A wasm plugin's runner hands it to the component as it does every
/// core message but `grant.update`.
pub const SECRET_CHANGED: &str = "secret.changed";

/// `secret.changed`'s params: which secret, and whether it holds a value now.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretChangedParams {
    /// The secret's id, as declared in `permissions.secrets`.
    pub id: String,
    /// `true` after `secrets.set`, `false` after `secrets.clear`.
    pub set: bool,
}

/// The prefix of a secret reference.
pub const REFERENCE_PREFIX: &str = "secret:";

/// Why a secret is not given.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretRefusal {
    /// Written `secret:` but not `secret:<plugin id>/<secret id>`.
    #[error("{0:?} is not a secret reference (secret:<plugin id>/<secret id>)")]
    Malformed(String),
    /// Another plugin's secret.
    #[error("the secret {0:?} belongs to another plugin")]
    OtherPlugin(String),
    /// A secret this plugin did not declare in `permissions.secrets`.
    #[error("the secret {0:?} is not declared in permissions.secrets")]
    Undeclared(String),
    /// Declared, but the person has not given it a value (or there is no secret store yet).
    #[error("the secret {0:?} has no value: the person has not set it")]
    NotSet(String),
    /// The secret store is locked: its master password was not given since Papote started.
    /// Not the same as [`SecretRefusal::NotSet`]: the person can unlock it and try again.
    #[error(
        "the secret {0:?} cannot be read: the secret store is locked; ask the person to unlock it"
    )]
    Locked(String),
    /// The store could not be read.
    #[error("the secret {id:?} could not be read: {why}")]
    Unavailable {
        /// The secret.
        id: String,
        /// Why.
        why: String,
    },
}

/// The secret id `text` refers to, when it is a reference (`secret:<plugin>/<id>`) to one of
/// `plugin`'s `declared` secrets. `Ok(None)`: not a reference at all, a plain value.
pub fn check_reference(
    text: &str,
    plugin: &PluginId,
    declared: &[String],
) -> Result<Option<String>, SecretRefusal> {
    let Some(rest) = text.strip_prefix(REFERENCE_PREFIX) else {
        return Ok(None);
    };
    let Some((owner, id)) = rest.split_once('/') else {
        return Err(SecretRefusal::Malformed(text.to_owned()));
    };
    if owner.is_empty() || id.is_empty() || id.contains('/') {
        return Err(SecretRefusal::Malformed(text.to_owned()));
    }
    if owner != plugin.as_str() {
        return Err(SecretRefusal::OtherPlugin(rest.to_owned()));
    }
    check_declared(id, declared)?;
    Ok(Some(id.to_owned()))
}

/// The words that may stand before a reference in a header value: the HTTP authentication
/// schemes whose credential is one opaque text (`Authorization: Bearer <token>`, GitHub's older
/// `token <token>`, and `Basic <base64 of user:password>`, the secret then being that base64).
pub const HEADER_SCHEMES: [&str; 3] = ["Bearer", "token", "Basic"];

/// The prefix of a reference to one of the person's connected accounts, which the runner swaps
/// for the account's access token (design: Connected accounts › 5.4):
/// `Authorization: Bearer account:google/me@gmail.com`. Read by
/// [`super::accounts::AccountReference::parse`].
pub const ACCOUNT_REFERENCE_PREFIX: &str = "account:";

/// Whether `text` starts as a reference: a secret's or an account's.
fn is_reference(text: &str) -> bool {
    text.starts_with(REFERENCE_PREFIX) || text.starts_with(ACCOUNT_REFERENCE_PREFIX)
}

/// A header value that holds a reference, split into what stays as written and the reference
/// to resolve: `("", "secret:git/token")` for a reference alone, `("Bearer ", "secret:git/token")`
/// for one after a scheme word of [`HEADER_SCHEMES`] (any case) and exactly one space. The
/// reference is a secret's (`secret:`) or an account's ([`ACCOUNT_REFERENCE_PREFIX`]); the
/// caller tells them apart by the prefix. `None` for any other value, which is sent as it is.
///
/// Nothing else is a template: the secret is the whole value or the whole credential of a
/// scheme, never a part of free text. A secret reference still goes through
/// [`check_reference`], which refuses a malformed one, another plugin's and an undeclared one;
/// an account reference goes through the runner's account rules.
pub fn header_reference(value: &str) -> Option<(&str, &str)> {
    if is_reference(value) {
        return Some(("", value));
    }
    let (scheme, reference) = value.split_once(' ')?;
    let known = HEADER_SCHEMES
        .iter()
        .any(|s| s.eq_ignore_ascii_case(scheme));
    (known && is_reference(reference)).then(|| value.split_at(scheme.len() + 1))
}

/// Refuses an `id` that is not among `declared`.
pub fn check_declared(id: &str, declared: &[String]) -> Result<(), SecretRefusal> {
    if declared.iter().any(|d| d == id) {
        Ok(())
    } else {
        Err(SecretRefusal::Undeclared(id.to_owned()))
    }
}

/// Why a [`SecretSource`] gave no value, apart from "not set".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretReadError {
    /// The store is locked (a master password not given yet): the caller tells the person,
    /// who can unlock it, rather than saying the secret is not set.
    #[error("the secret store is locked")]
    Locked,
    /// The store could not be read (a file or a vault failing).
    #[error("{0}")]
    Unavailable(String),
}

/// Where the core reads a secret's value: the secret store (wiki: Secrets), through
/// [`crate::secret_store::service::SecretService`]; [`NoSecretStore`] where there is none.
#[async_trait]
pub trait SecretSource: Send + Sync {
    /// The value of `plugin`'s secret `id`, `None` when the person has not set it, read for
    /// a use in `workspace` (where a "locked" notice goes). Only called for a declared secret.
    async fn read(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, SecretReadError>;

    /// Whether `plugin`'s secret `id` holds a value, without reading it: what
    /// `papote.show_secret` checks. A store that can list its keys should, so the value never
    /// leaves it; the default reads the value and drops it.
    async fn is_set(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<bool, SecretReadError> {
        Ok(self.read(workspace, plugin, id).await?.is_some())
    }
}

/// No secret store: every secret is unset. Tests and a host without a store use it.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSecretStore;

#[async_trait]
impl SecretSource for NoSecretStore {
    async fn read(
        &self,
        _workspace: &WorkspaceSlug,
        _plugin: &PluginId,
        _id: &str,
    ) -> Result<Option<String>, SecretReadError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_declared_secret_of_the_plugin_itself_is_resolved() -> Result<(), String> {
        let git = PluginId::parse("github")?;
        let declared = vec!["token".to_owned()];
        assert_eq!(
            check_reference("secret:github/token", &git, &declared),
            Ok(Some("token".into()))
        );
        assert_eq!(check_reference("Bearer x", &git, &declared), Ok(None));
        // A camelCase id (a `"type": "secret"` setting's key) is referred to as written.
        let camel = vec!["githubToken".to_owned()];
        assert_eq!(
            check_reference("secret:github/githubToken", &git, &camel),
            Ok(Some("githubToken".into()))
        );
        assert_eq!(
            check_reference("secret:github/githubtoken", &git, &camel),
            Err(SecretRefusal::Undeclared("githubtoken".into()))
        );
        let key = crate::secret_store::SecretKey::parse("secret:github/githubToken");
        assert_eq!(key.as_ref().map(|k| k.id()), Some("githubToken"));
        assert!(crate::show_secret::parse_reference("secret:github/githubToken").is_ok());
        assert_eq!(
            check_reference("secret:gitlab/token", &git, &declared),
            Err(SecretRefusal::OtherPlugin("gitlab/token".into()))
        );
        assert_eq!(
            check_reference("secret:github/other", &git, &declared),
            Err(SecretRefusal::Undeclared("other".into()))
        );
        for bad in [
            "secret:",
            "secret:github",
            "secret:github/",
            "secret:/x",
            "secret:github/a/b",
        ] {
            assert!(
                matches!(
                    check_reference(bad, &git, &declared),
                    Err(SecretRefusal::Malformed(_))
                ),
                "{bad}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_header_holds_a_reference_alone_or_after_one_scheme_word() {
        assert_eq!(
            header_reference("secret:git/token"),
            Some(("", "secret:git/token"))
        );
        for scheme in ["Bearer", "bearer", "token", "Basic"] {
            let value = format!("{scheme} secret:git/token");
            let prefix = format!("{scheme} ");
            assert_eq!(
                header_reference(&value),
                Some((prefix.as_str(), "secret:git/token")),
                "{value}"
            );
        }
        // What follows the word is checked as a reference, whatever it is.
        assert_eq!(
            header_reference("Bearer secret:gitlab/token extra"),
            Some(("Bearer ", "secret:gitlab/token extra"))
        );
        // An account reference takes the same two forms.
        assert_eq!(
            header_reference("Bearer account:google/me@gmail.com"),
            Some(("Bearer ", "account:google/me@gmail.com"))
        );
        assert_eq!(
            header_reference("account:google/me@gmail.com"),
            Some(("", "account:google/me@gmail.com"))
        );
        assert_eq!(header_reference("Digest account:google/me"), None);
        for plain in [
            "Bearer abc",
            "Digest secret:git/token",
            "Bearer  secret:git/token",
            "Bearer\tsecret:git/token",
            " secret:git/token",
            "Bearersecret:git/token",
            "see secret:git/token",
            "Bearer x secret:git/token",
            "",
        ] {
            assert_eq!(header_reference(plain), None, "{plain:?}");
        }
    }
}
