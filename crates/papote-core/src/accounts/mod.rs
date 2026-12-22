//! Connected accounts (design: `design/connected-accounts.md`): the person signs in once,
//! through their browser, to an outside service (Google, Microsoft, Meta); Papote keeps the
//! tokens in its secret store and renews them, and plugins use an account only when a grant
//! names it. The domain only, without IO:
//!
//! - [`catalogue`]: the providers, as data.
//! - [`id`], [`record`]: the names and the rows ([`Account`], [`OwnClient`]).
//! - [`ports`]: [`AccountStore`] (SQLite), [`AccountSecrets`] (the secret store, under the
//!   owner [`ACCOUNT_OWNER`] no plugin may take), [`AccountOAuth`] (the providers' endpoints,
//!   `papote-accounts`), [`AccountGrants`] (the plugins' grants).
//! - [`AccountService`]: the providers and the person's own clients, the accounts and their
//!   statuses, sign-out ([`sign_out`]), and the **only** way to a token ([`access`]): cached,
//!   renewed one at a time per account, a rotated refresh token saved before use.
//! - [`ConnectDesk`]: a sign-in through the browser, one per provider, saved through
//!   [`save`].
//! - [`narrow`]: the token a plugin gets, never wider than its grant: narrowed to the grant's
//!   scopes where the provider allows it, else refused while the account holds more.
//! - [`plugin_source`]: the service as the plugin host reaches it
//!   ([`crate::plugin::accounts::PluginAccountSource`]), once it has checked the plugin's grant.
//!
//! Tokens live only in the secret store (`secret:account/<id>.oauth`, the [`OAuthTokens`] JSON)
//! and the service's memory; a row never holds one, and no word of an error quotes one.
//!
//! [`OAuthTokens`]: crate::oauth::OAuthTokens

pub mod access;
mod cache;
pub mod catalogue;
pub mod connect;
pub mod id;
pub mod narrow;
pub mod plugin_source;
pub mod ports;
pub mod record;
pub mod save;
pub mod service;
pub mod sign_out;

#[cfg(any(test, feature = "fakes"))]
pub mod fake;
#[cfg(test)]
mod tests;

pub use access::AccessToken;
pub use catalogue::{Provider, provider, providers};
pub use connect::ConnectDesk;
pub use id::{ACCOUNT_OWNER, AccountKey, AccountSecret, ProviderId};
pub use ports::{
    AccountError, AccountGrants, AccountIdentity, AccountNews, AccountOAuth, AccountSecrets,
    AccountStore, ClientCredentials, ConnectPlan, ConnectSession, Connected, GrantsReservation,
    NewsHook,
};
pub use record::{Account, AccountStatus, OwnClient};
pub use save::{ConnectOutcome, ConnectRequest, PendingConnect};
pub use service::{AccountPorts, AccountService, ProviderState, SecretChange};
pub use sign_out::SignOutOutcome;
