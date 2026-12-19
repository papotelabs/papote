//! The IMAP servers the person set in the plugin's settings: up to [`SLOTS`] of them, each a
//! host, a port, a user name and a password kept in Papote's secret store as the plugin's own
//! secret `imap<n>Password` (never in the settings file). A manifest's settings cannot hold a list
//! of objects, so each server has its own numbered keys. A slot's provider is `custom` or
//! `gmail`, Gmail's server ([`crate::preset`]).

use serde_json::{Value, json};

use crate::preset::{GMAIL_HOST, GMAIL_PORT};

/// How many IMAP servers can be set.
pub const SLOTS: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// 1 to [`SLOTS`]: the account is `imap/<slot>`.
    pub slot: u8,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The id of its password secret.
    pub secret: String,
}

impl Server {
    /// `imap/<slot>`, what the tools take as `account`.
    pub fn account(&self) -> String {
        format!("imap/{}", self.slot)
    }

    /// What the person reads: its name, else the Gmail address for Gmail, else `user@host`.
    pub fn label(&self) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else if crate::preset::is_gmail(self) {
            self.user.clone()
        } else {
            format!("{}@{}", self.user, self.host)
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "account": self.account(), "provider": "imap", "label": self.label(),
            "host": self.host, "port": self.port, "user": self.user })
    }
}

/// The servers set in `settings` (the plugin's settings object). A slot's `imap<n>Provider` is
/// `custom` (or absent, or unknown): it counts once its host and user are set, a host being a
/// name or an address, nothing else. With `gmail`, the host and port are Gmail's whatever the
/// settings say, and the slot counts once its user (the Gmail address) is set.
pub fn servers(settings: &Value) -> Vec<Server> {
    (1..=SLOTS)
        .filter_map(|slot| {
            let text = |key: &str| {
                settings[format!("imap{slot}{key}")]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            };
            let gmail = text("Provider") == "gmail";
            let host = if gmail {
                GMAIL_HOST.to_owned()
            } else {
                text("Host").to_ascii_lowercase()
            };
            let user = text("User");
            if host.is_empty() || user.is_empty() || !host_ok(&host) {
                return None;
            }
            let port = if gmail {
                GMAIL_PORT
            } else {
                settings[format!("imap{slot}Port")]
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|p| *p > 0)
                    .unwrap_or(993)
            };
            Some(Server {
                slot,
                name: text("Name"),
                host,
                port,
                user,
                secret: format!("imap{slot}Password"),
            })
        })
        .collect()
}

/// Whether `host` is a plain host name or address: letters, digits, `.`, `-`, `:` (IPv6).
pub fn host_ok(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_counts_once_its_host_and_user_are_set() {
        let s = json!({
            "imap1Host": " Mail.Example.org ", "imap1User": "ann", "imap1Port": 993,
            "imap2Host": "imap.other.net", "imap2User": "", "imap2Port": 993,
            "imap3Host": "bad/host", "imap3User": "x",
        });
        let list = servers(&s);
        assert_eq!(list.len(), 1);
        let one = &list[0];
        assert_eq!(
            (one.slot, one.host.as_str(), one.port),
            (1, "mail.example.org", 993)
        );
        assert_eq!(one.secret, "imap1Password");
        assert_eq!(one.account(), "imap/1");
        assert_eq!(one.label(), "ann@mail.example.org");
        assert_eq!(one.to_json()["provider"], "imap");
    }

    #[test]
    fn a_name_and_a_port_are_kept_and_a_bad_port_is_993() {
        let s =
            json!({ "imap2Host": "h", "imap2User": "u", "imap2Name": "Work", "imap2Port": 70000 });
        let list = servers(&s);
        assert_eq!((list[0].label().as_str(), list[0].port), ("Work", 993));
        let s = json!({ "imap3Host": "h", "imap3User": "u", "imap3Port": 1993 });
        assert_eq!(servers(&s)[0].port, 1993);
        assert!(servers(&json!(null)).is_empty());
        assert!(!host_ok(""));
    }

    #[test]
    fn the_gmail_provider_sets_the_host_and_port_and_ignores_the_settings_ones() {
        let s = json!({
            "imap1Provider": "gmail", "imap1User": " ann@gmail.com ",
            "imap1Host": "mail.example.org", "imap1Port": 143,
            "imap2Provider": "gmail", "imap2Host": "",
            "imap3Provider": "gmail", "imap3User": "", "imap3Host": "imap.gmail.com",
        });
        let list = servers(&s);
        assert_eq!(list.len(), 1, "a Gmail slot counts once its address is set");
        let one = &list[0];
        assert_eq!(
            (one.slot, one.host.as_str(), one.port, one.user.as_str()),
            (1, "imap.gmail.com", 993, "ann@gmail.com")
        );
        assert_eq!(one.secret, "imap1Password");
        assert_eq!(one.label(), "ann@gmail.com");
        assert_eq!(one.to_json()["provider"], "imap");
    }

    #[test]
    fn a_custom_or_unknown_provider_reads_the_host_and_port() {
        for provider in [json!("custom"), json!("yahoo"), json!(3)] {
            let s = json!({ "imap1Provider": provider, "imap1Host": "h", "imap1User": "u", "imap1Port": 1993 });
            let list = servers(&s);
            assert_eq!((list[0].host.as_str(), list[0].port), ("h", 1993));
        }
        let s = json!({ "imap1Provider": "custom", "imap1User": "u" });
        assert!(servers(&s).is_empty(), "custom needs a host");
    }
}
