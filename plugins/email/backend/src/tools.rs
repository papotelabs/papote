//! The agent tools' descriptions and schemas, and their arguments read and checked. Every tool
//! reads; none sends, drafts, moves, deletes or flags mail.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::fence::SAID;
use crate::model::{BODY_DEFAULT, BODY_MAX};

/// The most messages one page lists.
pub const LIMIT_MAX: u64 = 25;
const LIMIT_DEFAULT: u64 = 10;
/// The longest search query, folder, id or cursor taken.
const TEXT_MAX: usize = 2048;

const ACCOUNT: &str = "Which mailbox: an `account` from list_accounts (`google/me@gmail.com`, \
`microsoft/me@outlook.com`, `imap/1`), or `google` / `microsoft` alone for the one connected \
account of that provider (Papote asks the person on a card to connect or allow it when needed).";

pub fn list() -> Value {
    let account = json!({ "type": "string", "description": ACCOUNT });
    json!([
        {
            "name": "list_accounts",
            "description": "The mailboxes this plugin can read: the Google and Microsoft accounts \
                the person granted it, and the IMAP servers set in its settings, each with the \
                `account` the other tools take. Read only: this plugin never sends, drafts, moves, \
                deletes or flags mail.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_folders",
            "description": format!("A mailbox's folders (Gmail: its labels), each with the `id` \
                list_messages takes as `folder`. {SAID}"),
            "inputSchema": { "type": "object", "properties": { "account": account },
                "required": ["account"], "additionalProperties": false }
        },
        {
            "name": "list_messages",
            "description": format!("One page of a folder's messages, newest first (Microsoft \
                sorts a search by relevance): id, from, subject, date, unread, and a snippet where \
                the server gives one. `query` searches: Gmail's search syntax (`from:ann \
                has:attachment`), Microsoft's `$search` words, or IMAP's TEXT search. `next` in \
                the answer is the `cursor` of the following page. Nothing is marked read. {SAID}"),
            "inputSchema": { "type": "object", "properties": {
                "account": account,
                "folder": { "type": "string", "description": "A folder id from list_folders; default the inbox (INBOX, or inbox for Microsoft)." },
                "query": { "type": "string", "description": "Search words, in the server's own syntax." },
                "limit": { "type": "integer", "minimum": 1, "maximum": LIMIT_MAX, "description": format!("Messages per page, default {LIMIT_DEFAULT}.") },
                "cursor": { "type": "string", "description": "`next` from the previous page." }
            }, "required": ["account"], "additionalProperties": false }
        },
        {
            "name": "read_message",
            "description": format!("One message: from, to, cc, subject, date, its body as plain \
                text (HTML made plain), and its attachments by name, type and size only (their \
                content is never read). Nothing is marked read. {SAID}"),
            "inputSchema": { "type": "object", "properties": {
                "account": account,
                "id": { "type": "string", "description": "A message id from list_messages." },
                "maxChars": { "type": "integer", "minimum": 1000, "maximum": BODY_MAX,
                    "description": format!("The most characters of the body shown, default {BODY_DEFAULT}.") }
            }, "required": ["account", "id"], "additionalProperties": false }
        }
    ])
}

/// Which mailbox a call names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    /// `google` or `microsoft`, with an account key or none (the one connected).
    Provider {
        provider: &'static str,
        key: Option<String>,
    },
    /// An IMAP server's slot.
    Imap(u8),
}

/// `account` read: `google[/key]`, `microsoft[/key]` or `imap/<n>`.
pub fn which(account: &str) -> Result<Which, String> {
    let (provider, key) = match account.split_once('/') {
        Some((p, k)) => (p, Some(k)),
        None => (account, None),
    };
    let key = key.map(str::trim).filter(|k| !k.is_empty());
    let bad = || {
        format!(
            "account: {account:?} is none of google, microsoft, google/<key>, microsoft/<key> or imap/<n>: call list_accounts"
        )
    };
    if key.is_some_and(|k| {
        k.len() > 128
            || !k
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._+@-".contains(c))
    }) {
        return Err(bad());
    }
    match provider.to_ascii_lowercase().as_str() {
        "google" => Ok(Which::Provider {
            provider: "google",
            key: key.map(str::to_ascii_lowercase),
        }),
        "microsoft" => Ok(Which::Provider {
            provider: "microsoft",
            key: key.map(str::to_ascii_lowercase),
        }),
        "imap" => key
            .and_then(|k| k.parse().ok())
            .map(Which::Imap)
            .ok_or_else(bad),
        _ => Err(bad()),
    }
}

fn text<'a>(args: &Args<'a>, key: &str) -> Result<Option<&'a str>, String> {
    let value = args
        .opt_string(key)?
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if value.is_some_and(|v| v.len() > TEXT_MAX) {
        return Err(format!("{key}: at most {TEXT_MAX} bytes"));
    }
    Ok(value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListArgs<'a> {
    pub account: Which,
    pub folder: Option<&'a str>,
    pub query: Option<&'a str>,
    pub limit: u32,
    pub cursor: Option<&'a str>,
}

pub fn account_arg(args: &Args<'_>) -> Result<Which, String> {
    which(args.string("account")?.trim())
}

pub fn folders_args(arguments: &Value) -> Result<Which, String> {
    let args = Args::new(arguments);
    args.only(&["account"])?;
    account_arg(&args)
}

pub fn list_args(arguments: &Value) -> Result<ListArgs<'_>, String> {
    let args = Args::new(arguments);
    args.only(&["account", "folder", "query", "limit", "cursor"])?;
    let limit = args
        .opt_int("limit", 1..=LIMIT_MAX)?
        .unwrap_or(LIMIT_DEFAULT);
    Ok(ListArgs {
        account: account_arg(&args)?,
        folder: text(&args, "folder")?,
        query: text(&args, "query")?,
        limit: u32::try_from(limit).unwrap_or(10),
        cursor: text(&args, "cursor")?,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadArgs<'a> {
    pub account: Which,
    pub id: &'a str,
    pub max_chars: usize,
}

pub fn read_args(arguments: &Value) -> Result<ReadArgs<'_>, String> {
    let args = Args::new(arguments);
    args.only(&["account", "id", "maxChars"])?;
    let id = text(&args, "id")?.ok_or("id: a message id from list_messages is needed")?;
    let max = args
        .opt_int("maxChars", 1000..=BODY_MAX as u64)?
        .unwrap_or(BODY_DEFAULT as u64);
    Ok(ReadArgs {
        account: account_arg(&args)?,
        id,
        max_chars: usize::try_from(max).unwrap_or(BODY_DEFAULT),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_read_as_a_provider_with_or_without_a_key_or_an_imap_slot() {
        assert_eq!(
            which("google").unwrap(),
            Which::Provider {
                provider: "google",
                key: None
            }
        );
        assert_eq!(
            which("Microsoft/Me@Outlook.com").unwrap(),
            Which::Provider {
                provider: "microsoft",
                key: Some("me@outlook.com".into())
            }
        );
        assert_eq!(which("imap/2").unwrap(), Which::Imap(2));
        for bad in ["yahoo", "imap", "imap/x", "google/a b", "google/a/b", ""] {
            assert!(which(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn list_arguments_have_defaults_and_bounds() {
        let v = json!({ "account": "imap/1" });
        let a = list_args(&v).unwrap();
        assert_eq!(
            (a.limit, a.folder, a.query, a.cursor),
            (10, None, None, None)
        );
        let v = json!({ "account": "google", "folder": " INBOX ", "query": "", "limit": 25 });
        let a = list_args(&v).unwrap();
        assert_eq!((a.folder, a.query, a.limit), (Some("INBOX"), None, 25));
        assert!(list_args(&json!({ "account": "google", "limit": 26 })).is_err());
        assert!(list_args(&json!({ "account": "google", "send": true })).is_err());
        assert!(list_args(&json!({})).is_err());
        let long = "x".repeat(3000);
        assert!(
            list_args(&json!({ "account": "google", "query": long }))
                .unwrap_err()
                .starts_with("query:")
        );
    }

    #[test]
    fn read_arguments_need_an_id() {
        let v = json!({ "account": "google", "id": "m1" });
        let a = read_args(&v).unwrap();
        assert_eq!((a.id, a.max_chars), ("m1", BODY_DEFAULT));
        assert!(
            read_args(&json!({ "account": "google" }))
                .unwrap_err()
                .starts_with("id:")
        );
        assert!(read_args(&json!({ "account": "google", "id": "m", "maxChars": 10 })).is_err());
        assert_eq!(
            folders_args(&json!({ "account": "imap/3" })).unwrap(),
            Which::Imap(3)
        );
    }

    #[test]
    fn every_tool_that_shows_email_text_says_it_is_untrusted() {
        let tools = list();
        let names: Vec<&str> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "list_accounts",
                "list_folders",
                "list_messages",
                "read_message"
            ]
        );
        for t in &tools.as_array().unwrap()[1..] {
            assert!(t["description"].as_str().unwrap().contains("untrusted"));
        }
    }
}
