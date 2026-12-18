//! The names of a connected account (design: Connected accounts › 4.4, 6): the provider's id,
//! the account key a person and a permission item read (`account:google/me@gmail.com`), and
//! the secret store's keys under the owner no plugin may take ([`ACCOUNT_OWNER`]).

use crate::ids::AccountId;
use crate::secret_store::SecretKey;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// The owner of every account's secrets (`secret:account/<id>.oauth`,
/// `secret:account/<provider>.client-secret`). Reserved as a plugin id
/// ([`crate::plugin::names::RESERVED_IDS`]), so no plugin can declare, read or set them.
pub const ACCOUNT_OWNER: &str = "account";

/// Longest provider id.
pub const MAX_PROVIDER_ID: usize = 32;

/// Longest account key.
pub const MAX_ACCOUNT_KEY: usize = 128;

/// A provider's id: `[a-z0-9-]{1,32}`, as the catalogue names it (`google`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct ProviderId(String);

impl ProviderId {
    /// Checks the characters and the length. Whether the catalogue has it is checked apart
    /// ([`super::catalogue::provider`]).
    pub fn parse(id: &str) -> Result<Self, String> {
        let ok = !id.is_empty()
            && id.len() <= MAX_PROVIDER_ID
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if ok {
            Ok(Self(id.to_owned()))
        } else {
            Err(format!(
                "provider {id:?} must be 1 to {MAX_PROVIDER_ID} lowercase letters, digits and '-'"
            ))
        }
    }

    /// A catalogue entry's id, known valid (checked by the catalogue's tests).
    pub(super) fn from_static(id: &'static str) -> Self {
        Self(id.to_owned())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ProviderId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// An account's key within its provider: the lowercased verified email (decided, design
/// § 10 Q5), else the provider's user id. `[a-z0-9._+@-]{1,128}`. Chosen at the first connect
/// and never changed, even when the email changes: the label follows the email, the key does
/// not, so a grant (`account:<provider>/<key>`) keeps naming the same account.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct AccountKey(String);

fn key_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '+' | '@' | '-')
}

impl AccountKey {
    /// Checks the characters and the length.
    pub fn parse(key: &str) -> Result<Self, String> {
        if !key.is_empty() && key.len() <= MAX_ACCOUNT_KEY && key.chars().all(key_char) {
            Ok(Self(key.to_owned()))
        } else {
            Err(format!(
                "account key {key:?} must be 1 to {MAX_ACCOUNT_KEY} of lowercase letters, digits \
                 and . _ + @ -"
            ))
        }
    }

    /// The key of an account first connected with `email` (when verified) and `subject`: the
    /// email lowercased when it is a valid key and `taken` does not refuse it, else the subject
    /// made a key (lowercased, other characters left out). `None` when neither can be one.
    pub fn choose(
        verified_email: Option<&str>,
        subject: &str,
        taken: impl Fn(&AccountKey) -> bool,
    ) -> Option<Self> {
        let from_email = verified_email
            .map(str::to_ascii_lowercase)
            .and_then(|e| Self::parse(&e).ok())
            .filter(|k| !taken(k));
        if from_email.is_some() {
            return from_email;
        }
        let cleaned: String = subject
            .to_ascii_lowercase()
            .chars()
            .filter(|c| key_char(*c))
            .take(MAX_ACCOUNT_KEY)
            .collect();
        Self::parse(&cleaned).ok().filter(|k| !taken(k))
    }

    /// The key as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AccountKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for AccountKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// A secret of the accounts, each under its own key of the owner [`ACCOUNT_OWNER`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountSecret {
    /// An account's tokens, the [`crate::oauth::OAuthTokens`] JSON:
    /// `secret:account/<account id>.oauth`.
    Tokens(AccountId),
    /// The person's own client secret for a provider:
    /// `secret:account/<provider>.client-secret`.
    ClientSecret(ProviderId),
}

impl AccountSecret {
    /// The secret's id within the owner `account`. Always a valid secret id: an account id is
    /// `ac_` and base32, a provider id `[a-z0-9-]`.
    pub fn id(&self) -> String {
        match self {
            Self::Tokens(id) => format!("{id}.oauth"),
            Self::ClientSecret(provider) => format!("{provider}.client-secret"),
        }
    }

    /// The store's key.
    pub fn key(&self) -> SecretKey {
        SecretKey::account(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::names::PluginId;

    #[test]
    fn the_account_owner_is_no_plugins() {
        assert!(PluginId::parse(ACCOUNT_OWNER).is_err());
        let id = AccountId::parse("ac_01JD3X9A2K0000000000000000").unwrap();
        let tokens = AccountSecret::Tokens(id).key();
        assert_eq!(
            tokens.to_string(),
            "secret:account/ac_01JD3X9A2K0000000000000000.oauth"
        );
        assert_eq!(SecretKey::parse(&tokens.to_string()), Some(tokens));
        let google = ProviderId::parse("google").unwrap();
        assert_eq!(
            AccountSecret::ClientSecret(google).key().to_string(),
            "secret:account/google.client-secret"
        );
    }

    #[test]
    fn provider_ids_and_keys() {
        assert!(ProviderId::parse("google").is_ok());
        for bad in ["", "Google", "a/b", &"a".repeat(33)] {
            assert!(ProviderId::parse(bad).is_err(), "{bad}");
        }
        assert!(AccountKey::parse("me+x@gmail.com").is_ok());
        for bad in ["", "Me@gmail.com", "a b", "a/b", &"a".repeat(129)] {
            assert!(AccountKey::parse(bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<AccountKey>("\"A\"").is_err());
    }

    #[test]
    fn the_key_is_the_verified_email_else_the_subject() {
        let none = |_: &AccountKey| false;
        let key = AccountKey::choose(Some("Me@Gmail.com"), "1234", none).unwrap();
        assert_eq!(key.as_str(), "me@gmail.com");
        let key = AccountKey::choose(None, "AbC-1234", none).unwrap();
        assert_eq!(key.as_str(), "abc-1234");
        let odd = AccountKey::choose(Some("o'neil@x.com"), "99", none).unwrap();
        assert_eq!(odd.as_str(), "99", "an email that cannot be a key");
        let taken = |k: &AccountKey| k.as_str() == "me@gmail.com";
        let key = AccountKey::choose(Some("me@gmail.com"), "77", taken).unwrap();
        assert_eq!(key.as_str(), "77", "another account has the email");
        assert_eq!(AccountKey::choose(None, "!!!", none), None);
    }
}
