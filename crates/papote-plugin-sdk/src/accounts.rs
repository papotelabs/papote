//! The person's connected accounts, as a plugin uses them (design: Connected accounts › 5.4,
//! 5.5). A plugin never holds an account's token: it sends its requests with
//! `http::Get::account` or `http::Post::account` (feature `http`), which write the reference
//! `Authorization: Bearer account:<provider>/<key>`, and the runner puts the token in, only over
//! https to one of the provider's API hosts, only for an account granted to the plugin.
//!
//! ```no_run
//! # #[cfg(target_arch = "wasm32")]
//! # fn mail() -> Result<(), String> {
//! use papote_plugin_sdk::accounts;
//! use papote_plugin_sdk::http::Get;
//!
//! // During an agent's tool call: granted already, or asked of the person on a card.
//! let account = accounts::ensure("google", &["gmail.readonly"], None)?;
//! let inbox = Get::new("https://gmail.googleapis.com/gmail/v1/users/me/messages")
//!     .account(&account)
//!     .send()?;
//! # Ok(()) }
//! ```
//!
//! A refusal's words end with one code a plugin can test ([`refusal_code`]):
//! `account-not-granted`, `account-missing`, `needs-sign-in`, `missing-scopes: <names>`,
//! `store-locked`, `host-not-allowed`, `unavailable`. The core sends the notification
//! `account.changed` `{ account, status }` when a granted account changes (`missing` once signed
//! out), through the plugin's own `handle`.

use serde_json::Value;

/// The codes a refusal ends with, after `; `.
pub const CODES: [&str; 7] = [
    "account-not-granted",
    "account-missing",
    "needs-sign-in",
    "missing-scopes",
    "store-locked",
    "host-not-allowed",
    "unavailable",
];

/// The code `message` (a refusal, as the runner or the core wrote it) ends with:
/// `account-not-granted`, or `missing-scopes: gmail.send` with the scopes; `None` for words that
/// end with none of [`CODES`].
pub fn refusal_code(message: &str) -> Option<&str> {
    let (_, code) = message.rsplit_once("; ")?;
    CODES
        .iter()
        .any(|c| code == *c || code.strip_prefix(c).is_some_and(|r| r.starts_with(": ")))
        .then_some(code)
}

/// One account granted to the plugin, as `account.list` answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// `<provider>/<key>` (`google/me@gmail.com`): what `http::Get::account` takes.
    pub account: String,
    /// The provider (`google`).
    pub provider: String,
    /// What the person reads.
    pub label: String,
    /// The scopes granted to the plugin with it.
    pub scopes: Vec<String>,
    /// `ready`, `needsSignIn`, `missingScopes`, `expiresSoon`, `connecting` or `missing`.
    pub status: String,
}

impl Account {
    /// One entry of `account.list`'s `accounts`; `None` when it does not read as one.
    pub fn from_value(value: &Value) -> Option<Account> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        let scopes = value
            .get("scopes")?
            .as_array()?
            .iter()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect();
        Some(Account {
            account: text("account")?,
            provider: text("provider")?,
            label: text("label")?,
            scopes,
            status: text("status")?,
        })
    }
}

/// `account.list`'s answer (`{ "accounts": [...] }`) as accounts.
pub fn accounts_of(answer: &Value) -> Vec<Account> {
    answer
        .get("accounts")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Account::from_value).collect())
        .unwrap_or_default()
}

/// `account.ensure`'s params.
pub fn ensure_params(provider: &str, scopes: &[&str], account: Option<&str>) -> Value {
    let mut params = serde_json::json!({ "provider": provider, "scopes": scopes });
    if let (Some(key), Some(map)) = (account, params.as_object_mut()) {
        map.insert("account".into(), Value::from(key));
    }
    params
}

/// The accounts granted to the plugin in its workspace, never another.
#[cfg(target_arch = "wasm32")]
pub fn list() -> Result<Vec<Account>, String> {
    let answer = crate::component::accounts::request("account.list", "{}")?;
    let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
    Ok(accounts_of(&answer))
}

/// An account of `provider` with `scopes` (among those the manifest declares for it), while
/// serving an agent's tool call: granted already, or once the person allowed it on a card.
/// `account` names one by its key (`me@gmail.com`); without it, the provider's one connected
/// account. Answers `<provider>/<key>`.
#[cfg(target_arch = "wasm32")]
pub fn ensure(provider: &str, scopes: &[&str], account: Option<&str>) -> Result<String, String> {
    let params = ensure_params(provider, scopes, account).to_string();
    let answer = crate::component::accounts::request("account.ensure", &params)?;
    let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
    answer
        .get("account")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "account.ensure answered no account".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_refusal_ends_with_its_code() {
        let words = "refused by the Papote sandbox: the account google/me is not granted to this \
                     plugin in this workspace; account-not-granted";
        assert_eq!(refusal_code(words), Some("account-not-granted"));
        assert_eq!(
            refusal_code("lacks scopes; missing-scopes: gmail.send"),
            Some("missing-scopes: gmail.send")
        );
        assert_eq!(refusal_code("a; b"), None);
        assert_eq!(refusal_code("no code here"), None);
        assert_eq!(refusal_code("x; missing-scopesgmail"), None);
    }

    #[test]
    fn the_list_and_the_params_read_and_write_as_the_core_does() {
        let answer = json!({ "accounts": [{ "account": "google/me@gmail.com",
            "provider": "google", "label": "Me", "scopes": ["gmail.readonly"],
            "status": "ready" }, { "odd": true }] });
        let accounts = accounts_of(&answer);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account, "google/me@gmail.com");
        assert_eq!(accounts[0].scopes, ["gmail.readonly"]);
        assert_eq!(
            ensure_params("google", &["gmail.readonly"], Some("me@gmail.com")),
            json!({ "provider": "google", "scopes": ["gmail.readonly"],
                    "account": "me@gmail.com" })
        );
        assert_eq!(
            ensure_params("microsoft", &[], None),
            json!({ "provider": "microsoft", "scopes": [] })
        );
    }
}
