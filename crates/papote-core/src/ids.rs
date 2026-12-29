//! Typed, prefixed, ULID-style ids: `c_…` conversation, `m_…` message, `r_…` run, `k_…` card,
//! `a_…` attachment, `n_…` notification, `t_…` terminal session, `x_…` script run, `i_…` install
//! plan, `ac_…` connected account, `bg_…` background activity, `ps_…` push subscription.
//!
//! An id is `<prefix>_<26 Crockford base32 chars>`: sortable by creation time and opaque.
//! The core never makes the random part itself (that needs the OS); it asks an [`IdGen`].

use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Length of the ULID part of an id.
pub const ULID_LEN: usize = 26;

/// Source of fresh ULIDs (26 Crockford base32 characters, time-sortable).
///
/// Implemented with the OS clock and randomness in `papote-server`; faked with a counter in tests.
pub trait IdGen: Send + Sync {
    /// A new ULID, greater than every ULID this source returned before.
    fn ulid(&self) -> String;

    /// 128 unpredictable bits, for a secret such as a one-time token (a ULID's random part is
    /// only 80 bits and, within a millisecond, increments). `None` when the source has no
    /// randomness to give: the default, so a source that is not meant for secrets fails closed.
    fn secret_bytes(&self) -> Option<[u8; 16]> {
        None
    }
}

/// The id given is not `<prefix>_<ulid>`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid id {id:?}: expected {prefix}_ followed by 26 base32 characters")]
pub struct InvalidId {
    /// The text received.
    pub id: String,
    /// The prefix that was expected.
    pub prefix: &'static str,
}

fn is_crockford(c: char) -> bool {
    c.is_ascii_digit() || (c.is_ascii_uppercase() && !matches!(c, 'I' | 'L' | 'O' | 'U'))
}

fn check(prefix: &'static str, id: &str) -> Result<(), InvalidId> {
    let ok = id
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('_'))
        .is_some_and(|ulid| ulid.len() == ULID_LEN && ulid.chars().all(is_crockford));
    if ok {
        Ok(())
    } else {
        Err(InvalidId {
            id: id.to_owned(),
            prefix,
        })
    }
}

macro_rules! prefixed_id {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
        #[ts(export)]
        pub struct $name(String);

        impl $name {
            /// The type prefix, without the underscore.
            pub const PREFIX: &'static str = $prefix;

            /// A fresh id from `ids`.
            pub fn generate(ids: &dyn IdGen) -> Self {
                Self(format!("{}_{}", $prefix, ids.ulid()))
            }

            /// Checks the prefix and the ULID part.
            pub fn parse(id: &str) -> Result<Self, InvalidId> {
                check($prefix, id).map(|()| Self(id.to_owned()))
            }

            /// The id as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                Self::parse(&s).map_err(serde::de::Error::custom)
            }
        }
    };
}

prefixed_id!(
    /// A conversation (`c_…`); carried in URLs as `?c=<id>`.
    ConversationId,
    "c"
);
prefixed_id!(
    /// A message (`m_…`); linked as `/c/<conversation>#m_…`.
    MessageId,
    "m"
);
prefixed_id!(
    /// One run of the agent loop for one person's message: a turn (`r_…`).
    RunId,
    "r"
);
prefixed_id!(
    /// A card record (`k_…`).
    CardId,
    "k"
);
prefixed_id!(
    /// An image attached to a conversation (`a_…`): uploaded by `attachment.add`, then tied
    /// to the message that sends it. Never in a URL.
    AttachmentId,
    "a"
);

prefixed_id!(
    /// An entry of the person's notifications, the bell (`n_…`): a `papote.notify` call, a
    /// turn that needs them or finished, a plugin's notice. Never in a URL.
    NotificationId,
    "n"
);

prefixed_id!(
    /// A terminal session of the Terminal plugin (`t_…`): one running shell, held by the core
    /// and not by the plugin, so it outlives the plugin's process. In the Terminal tab's
    /// address (`?session=<id>`) and its `terminal:<id>` links. Never stored: sessions end
    /// with the server.
    TerminalSessionId,
    "t"
);

prefixed_id!(
    /// A run of the Runner plugin (`x_…`): one start of a project's script, held by the core
    /// (`papote-runs`) so it outlives the plugin's process. Not a [`RunId`], a turn of an
    /// agent. In the Runner tab's address (`?run=<id>`) and kept in the plugin's history, so
    /// it must stay unique across server restarts, which a counter would not.
    ScriptRunId,
    "x"
);

prefixed_id!(
    /// A connected account (`ac_…`, wiki: Connected accounts): the opaque key of its tokens in
    /// the secret store (`secret:account/<id>.oauth`) and of its row. Never the email: a secret
    /// id cannot hold `@`, and the email may change while the account stays.
    AccountId,
    "ac"
);

prefixed_id!(
    /// A plan of installing a plugin from a folder or a zip (`i_…`), as `plugin.installPlan`
    /// answered it: its unpacked package is kept under it until `plugin.install` applies it or
    /// it expires. Never stored, never in a URL.
    InstallPlanId,
    "i"
);

prefixed_id!(
    /// A background activity (`bg_…`, [`crate::background`]): one piece of work shown in the
    /// status bar's tray while it runs. Never stored, never in a URL.
    BackgroundId,
    "bg"
);

prefixed_id!(
    /// A Web Push subscription of a browser (`ps_…`, [`crate::push`]): the opaque handle the
    /// shell keeps for it. A new one at each `push.subscribe`, so a stale handle never reaches
    /// the subscription that replaced it. Never in a URL.
    PushSubscriptionId,
    "ps"
);

/// The id of a tool call, as the provider gave it (e.g. Anthropic's `toolu_…`).
///
/// Not a Papote id: it must go back to the provider unchanged with the result.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ToolCallId(pub String);

/// A workspace's slug: lowercase letters, digits and `-`, as in `/w/<slug>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceSlug(String);

/// The slug given is not lowercase letters, digits and `-`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid workspace slug {0:?}: lowercase letters, digits and '-', 1 to 64 characters")]
pub struct InvalidSlug(pub String);

impl WorkspaceSlug {
    /// Checks the slug's characters and length.
    pub fn parse(slug: &str) -> Result<Self, InvalidSlug> {
        let ok = (1..=64).contains(&slug.len())
            && !slug.starts_with('-')
            && slug
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if ok {
            Ok(Self(slug.to_owned()))
        } else {
            Err(InvalidSlug(slug.to_owned()))
        }
    }

    /// The slug as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorkspaceSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for WorkspaceSlug {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ULID: &str = "01JD3X9A2K0000000000000000";

    #[test]
    fn parses_a_prefixed_ulid() {
        let id = ConversationId::parse(&format!("c_{ULID}")).unwrap();
        assert_eq!(id.as_str(), format!("c_{ULID}"));
    }

    #[test]
    fn refuses_a_wrong_prefix_or_body() {
        assert!(ConversationId::parse(&format!("m_{ULID}")).is_err());
        assert!(ConversationId::parse("c_short").is_err());
        assert!(ConversationId::parse(&format!("c_{}", ULID.replace('0', "I"))).is_err());
        assert!(ConversationId::parse(&format!("c{ULID}")).is_err());
    }

    #[test]
    fn deserializing_checks_the_prefix() {
        let ok: Result<MessageId, _> = serde_json::from_str(&format!("\"m_{ULID}\""));
        assert!(ok.is_ok());
        let bad: Result<MessageId, _> = serde_json::from_str(&format!("\"c_{ULID}\""));
        assert!(bad.is_err());
    }

    #[test]
    fn slugs_are_lowercase() {
        assert!(WorkspaceSlug::parse("dev-2").is_ok());
        assert!(WorkspaceSlug::parse("Dev").is_err());
        assert!(WorkspaceSlug::parse("").is_err());
        assert!(WorkspaceSlug::parse("-x").is_err());
    }
}
