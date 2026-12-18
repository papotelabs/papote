//! Outlook and Microsoft 365 mail through Microsoft Graph (`/me/mailFolders`, `/me/messages`,
//! `/me/messages/{id}`), each request sent as the person's Microsoft account: the runner puts the
//! token in. Read only: `Mail.Read` is the only scope asked, and a GET never marks a message read.

use serde_json::Value;

use crate::host::{Host, get_json};
use crate::model::{Attachment, Folder, Message, Page, Summary};
use crate::text::{encode, html_to_text, squeeze};

const API: &str = "https://graph.microsoft.com/v1.0/me";
/// The scope asked of the person's Microsoft account.
pub const SCOPE: &str = "Mail.Read";
/// The folder a list reads when none is named: Graph's well-known name.
pub const INBOX: &str = "inbox";
const SUMMARY_FIELDS: &str = "id,subject,from,receivedDateTime,isRead,hasAttachments,bodyPreview";

pub fn folders(host: &mut dyn Host, account: &str) -> Result<Vec<Folder>, String> {
    let url =
        format!("{API}/mailFolders?$top=100&$select=id,displayName,totalItemCount,unreadItemCount");
    Ok(parse_folders(&get_json(host, &url, account, &[])?))
}

pub fn parse_folders(v: &Value) -> Vec<Folder> {
    v["value"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            Some(Folder {
                id: f["id"].as_str()?.to_owned(),
                name: f["displayName"].as_str().unwrap_or_default().to_owned(),
                total: f["totalItemCount"].as_u64(),
                unread: f["unreadItemCount"].as_u64(),
            })
        })
        .collect()
}

/// The URL of a folder's first page. `$search` cannot be ordered: Graph sorts by relevance then.
pub fn list_url(folder: &str, query: Option<&str>, limit: u32) -> String {
    let mut url = format!(
        "{API}/mailFolders/{}/messages?$top={limit}&$select={SUMMARY_FIELDS}",
        encode(folder)
    );
    match query {
        Some(q) => {
            let q = q.replace('"', "");
            url.push_str(&format!("&$search={}", encode(&format!("\"{q}\""))));
        }
        None => url.push_str("&$orderby=receivedDateTime%20desc"),
    }
    url
}

/// Whether `cursor` is a next page Graph gave: a URL of this API for the signed-in person only,
/// so a cursor cannot send the account's token anywhere else.
pub fn cursor_ok(cursor: &str) -> bool {
    cursor.starts_with(&format!("{API}/mailFolders/")) && !cursor.contains("..")
}

pub fn list(
    host: &mut dyn Host,
    account: &str,
    folder: &str,
    query: Option<&str>,
    limit: u32,
    cursor: Option<&str>,
) -> Result<Page, String> {
    let url = match cursor {
        Some(c) if cursor_ok(c) => c.to_owned(),
        Some(_) => {
            return Err("cursor: not a next page this tool gave for a Microsoft account".into());
        }
        None => list_url(folder, query, limit),
    };
    Ok(parse_page(&get_json(host, &url, account, &[])?))
}

pub fn parse_page(v: &Value) -> Page {
    let messages = v["value"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|m| Summary {
            id: m["id"].as_str().unwrap_or_default().to_owned(),
            from: address(&m["from"]),
            subject: m["subject"].as_str().unwrap_or_default().to_owned(),
            date: m["receivedDateTime"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            unread: m["isRead"].as_bool().map(|r| !r),
            has_attachments: m["hasAttachments"].as_bool(),
            snippet: m["bodyPreview"].as_str().unwrap_or_default().to_owned(),
        })
        .collect();
    Page {
        messages,
        next: v["@odata.nextLink"].as_str().map(str::to_owned),
    }
}

/// A recipient (`{ emailAddress: { name, address } }`) as `Name <address>`.
fn address(v: &Value) -> String {
    let name = v["emailAddress"]["name"].as_str().unwrap_or_default();
    let address = v["emailAddress"]["address"].as_str().unwrap_or_default();
    match (name.is_empty() || name == address, address.is_empty()) {
        (true, _) => address.to_owned(),
        (false, true) => name.to_owned(),
        (false, false) => format!("{name} <{address}>"),
    }
}

fn addresses(v: &Value) -> String {
    v.as_array()
        .map(|l| l.iter().map(address).collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}

pub fn read(host: &mut dyn Host, account: &str, id: &str) -> Result<Message, String> {
    let url = format!(
        "{API}/messages/{}?$select=id,subject,from,toRecipients,ccRecipients,receivedDateTime,\
         body,hasAttachments",
        encode(id)
    );
    // Graph converts the body to text itself when asked.
    let prefer = [("Prefer", "outlook.body-content-type=\"text\"")];
    let v = get_json(host, &url, account, &prefer)?;
    let mut message = parse_message(&v);
    if v["hasAttachments"] == true {
        // Names and sizes only: `contentBytes` is never selected.
        let url = format!(
            "{API}/messages/{}/attachments?$select=name,contentType,size",
            encode(id)
        );
        message.attachments = parse_attachments(&get_json(host, &url, account, &[])?);
    }
    Ok(message)
}

pub fn parse_message(v: &Value) -> Message {
    let content = v["body"]["content"].as_str().unwrap_or_default();
    let text = if v["body"]["contentType"]
        .as_str()
        .is_some_and(|t| t.eq_ignore_ascii_case("html"))
    {
        html_to_text(content)
    } else {
        squeeze(content)
    };
    Message {
        id: v["id"].as_str().unwrap_or_default().to_owned(),
        from: address(&v["from"]),
        to: addresses(&v["toRecipients"]),
        cc: addresses(&v["ccRecipients"]),
        subject: v["subject"].as_str().unwrap_or_default().to_owned(),
        date: v["receivedDateTime"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        text,
        attachments: Vec::new(),
    }
}

pub fn parse_attachments(v: &Value) -> Vec<Attachment> {
    v["value"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|a| Attachment {
            name: a["name"].as_str().unwrap_or("unnamed").to_owned(),
            mime: a["contentType"].as_str().unwrap_or_default().to_owned(),
            size: a["size"].as_u64().unwrap_or(0),
        })
        .collect()
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
