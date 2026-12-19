//! Gmail through its REST API (`users.labels.list`, `users.messages.list`, `users.messages.get`),
//! each request sent as the person's Google account: the runner puts the token in, the plugin
//! never holds it. Read only: `gmail.readonly` is the only scope asked, and a GET never marks a
//! message read.

use serde_json::Value;

use crate::decode::{base64, charset_text, header_words};
use crate::host::{Host, get_json};
use crate::model::{Attachment, Folder, Message, Page, Summary};
use crate::text::{encode, entities, html_to_text, squeeze};

const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
/// The scope asked of the person's Google account.
pub const SCOPE: &str = "gmail.readonly";
/// How deep a message's parts are read.
const MAX_DEPTH: usize = 12;

pub fn labels(host: &mut dyn Host, account: &str) -> Result<Vec<Folder>, String> {
    let v = get_json(host, &format!("{API}/labels"), account, &[])?;
    Ok(parse_labels(&v))
}

/// `users.labels.list`'s answer as folders: the system labels first, then the person's by name.
pub fn parse_labels(v: &Value) -> Vec<Folder> {
    let mut list: Vec<(bool, Folder)> = v["labels"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|l| {
            let id = l["id"].as_str()?;
            let name = l["name"].as_str().unwrap_or(id);
            let folder = Folder {
                id: id.to_owned(),
                name: name.to_owned(),
                total: l["messagesTotal"].as_u64(),
                unread: l["messagesUnread"].as_u64(),
            };
            Some((l["type"] != "system", folder))
        })
        .collect();
    list.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
    list.into_iter().map(|(_, f)| f).collect()
}

/// The URL of `users.messages.list`.
pub fn list_url(label: &str, query: Option<&str>, limit: u32, cursor: Option<&str>) -> String {
    let mut url = format!("{API}/messages?maxResults={limit}");
    if !label.is_empty() {
        url.push_str(&format!("&labelIds={}", encode(label)));
    }
    if let Some(q) = query {
        url.push_str(&format!("&q={}", encode(q)));
    }
    if let Some(c) = cursor {
        url.push_str(&format!("&pageToken={}", encode(c)));
    }
    url
}

/// A page of messages, newest first: the list, then each message's headers (one GET each).
pub fn list(
    host: &mut dyn Host,
    account: &str,
    label: &str,
    query: Option<&str>,
    limit: u32,
    cursor: Option<&str>,
) -> Result<Page, String> {
    let v = get_json(host, &list_url(label, query, limit, cursor), account, &[])?;
    let (ids, next) = parse_list(&v);
    let mut messages = Vec::with_capacity(ids.len());
    for id in ids {
        let url = format!(
            "{API}/messages/{}?format=metadata&metadataHeaders=From&metadataHeaders=Subject\
             &metadataHeaders=Date",
            encode(&id)
        );
        messages.push(parse_summary(&get_json(host, &url, account, &[])?));
    }
    Ok(Page { messages, next })
}

/// `users.messages.list`'s ids and next page token.
pub fn parse_list(v: &Value) -> (Vec<String>, Option<String>) {
    let ids = v["messages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|m| m["id"].as_str().map(str::to_owned))
        .collect();
    (ids, v["nextPageToken"].as_str().map(str::to_owned))
}

fn header(payload: &Value, name: &str) -> String {
    payload["headers"]
        .as_array()
        .and_then(|h| {
            h.iter().find(|x| {
                x["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        })
        .and_then(|x| x["value"].as_str())
        .map(header_words)
        .unwrap_or_default()
}

/// One message of `format=metadata` as a summary.
pub fn parse_summary(v: &Value) -> Summary {
    let labels: Vec<&str> = v["labelIds"]
        .as_array()
        .map(|l| l.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    Summary {
        id: v["id"].as_str().unwrap_or_default().to_owned(),
        from: header(&v["payload"], "From"),
        subject: header(&v["payload"], "Subject"),
        date: header(&v["payload"], "Date"),
        unread: Some(labels.contains(&"UNREAD")),
        has_attachments: None,
        snippet: entities(v["snippet"].as_str().unwrap_or_default()),
    }
}

pub fn read(host: &mut dyn Host, account: &str, id: &str) -> Result<Message, String> {
    let url = format!("{API}/messages/{}?format=full", encode(id));
    Ok(parse_message(&get_json(host, &url, account, &[])?))
}

/// What walking the parts found.
#[derive(Default)]
struct Found {
    plain: Option<String>,
    html: Option<String>,
    attachments: Vec<Attachment>,
}

/// One message of `format=full`: its headers, its text and its attachments' names and sizes.
/// An attachment's content is never fetched (`attachmentId` is ignored).
pub fn parse_message(v: &Value) -> Message {
    let payload = &v["payload"];
    let mut found = Found::default();
    walk(payload, 0, &mut found);
    let text = match (found.plain, found.html) {
        (Some(p), _) if !p.trim().is_empty() => squeeze(&p),
        (_, Some(h)) => html_to_text(&h),
        (Some(p), None) => p,
        (None, None) => String::new(),
    };
    Message {
        id: v["id"].as_str().unwrap_or_default().to_owned(),
        from: header(payload, "From"),
        to: header(payload, "To"),
        cc: header(payload, "Cc"),
        subject: header(payload, "Subject"),
        date: header(payload, "Date"),
        text,
        attachments: found.attachments,
    }
}

fn walk(part: &Value, depth: usize, found: &mut Found) {
    let mime = part["mimeType"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if let Some(parts) = part["parts"].as_array()
        && depth < MAX_DEPTH
    {
        for p in parts {
            walk(p, depth + 1, found);
        }
        return;
    }
    let name = part["filename"].as_str().unwrap_or_default();
    let body = &part["body"];
    if name.is_empty() && (mime == "text/plain" || mime == "text/html") {
        // Gmail gives the part's bytes decoded from their transfer encoding, in their charset.
        let data = body["data"].as_str().unwrap_or_default();
        let (_, params) = crate::mime::params(&header(part, "Content-Type"));
        let charset = params
            .iter()
            .find(|(n, _)| n == "charset")
            .map_or("utf-8", |(_, v)| v);
        let text = charset_text(&base64(data.as_bytes()), charset);
        let slot = if mime == "text/plain" {
            &mut found.plain
        } else {
            &mut found.html
        };
        if slot.is_none() {
            *slot = Some(text);
            return;
        }
    }
    if name.is_empty() && body["attachmentId"].is_null() && !mime.starts_with("text/") {
        // An empty container (a multipart beyond the depth, or with no parts).
        if mime.starts_with("multipart/") || body["size"].as_u64().unwrap_or(0) == 0 {
            return;
        }
    }
    found.attachments.push(Attachment {
        name: if name.is_empty() {
            "unnamed".into()
        } else {
            name.to_owned()
        },
        mime,
        size: body["size"].as_u64().unwrap_or(0),
    });
}

#[cfg(test)]
#[path = "gmail_tests.rs"]
mod tests;
