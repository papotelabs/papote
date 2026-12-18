use super::*;
use crate::host::fake::FakeHost;
use serde_json::json;

#[test]
fn labels_put_the_system_ones_first() {
    let v = json!({ "labels": [
        { "id": "Label_2", "name": "Work", "type": "user" },
        { "id": "INBOX", "name": "INBOX", "type": "system", "messagesTotal": 12, "messagesUnread": 3 },
        { "name": "no id" },
        { "id": "Label_1", "name": "Bills", "type": "user" },
    ] });
    let names: Vec<String> = parse_labels(&v).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["INBOX", "Bills", "Work"]);
    assert_eq!(parse_labels(&v)[0].unread, Some(3));
    assert!(parse_labels(&json!({})).is_empty());
}

#[test]
fn the_list_url_encodes_its_query_and_page_token() {
    assert_eq!(
        list_url("INBOX", Some("from:ann is:unread"), 10, Some("t/1")),
        "https://gmail.googleapis.com/gmail/v1/users/me/messages?maxResults=10&labelIds=INBOX\
         &q=from%3Aann%20is%3Aunread&pageToken=t%2F1"
    );
    assert_eq!(
        list_url("", None, 5, None),
        "https://gmail.googleapis.com/gmail/v1/users/me/messages?maxResults=5"
    );
}

#[test]
fn a_page_lists_then_reads_each_message_as_the_account() {
    let mut host = FakeHost::default();
    let base = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
    host.answers.push((
        format!("{base}?"),
        200,
        json!({ "messages": [{ "id": "m1", "threadId": "t" }], "nextPageToken": "p2" }).to_string(),
    ));
    host.answers.push((
        format!("{base}/m1"),
        200,
        json!({
        "id": "m1", "labelIds": ["INBOX", "UNREAD"], "snippet": "It&#39;s here",
        "payload": { "headers": [
            { "name": "From", "value": "=?utf-8?Q?L=C3=A9a?= <lea@example.org>" },
            { "name": "subject", "value": "Hello" },
            { "name": "Date", "value": "Tue, 1 Dec 2026 10:00:00 +0100" } ] } })
        .to_string(),
    ));
    let page = list(&mut host, "google/me@gmail.com", "INBOX", None, 10, None).unwrap();
    assert_eq!(page.next.as_deref(), Some("p2"));
    let s = &page.messages[0];
    assert_eq!(
        (s.from.as_str(), s.subject.as_str(), s.unread),
        ("Léa <lea@example.org>", "Hello", Some(true))
    );
    assert_eq!(s.snippet, "It's here");
    assert!(
        host.sent
            .iter()
            .all(|(_, account, _)| account == "google/me@gmail.com")
    );
    assert!(host.sent[1].0.contains("format=metadata"));
}

#[test]
fn a_full_message_gives_its_text_and_attachment_sizes_only() {
    let v = json!({ "id": "m1", "payload": {
        "mimeType": "multipart/mixed",
        "headers": [{ "name": "From", "value": "a@example.org" }, { "name": "To", "value": "b@example.org" },
                    { "name": "Subject", "value": "Report" }],
        "parts": [
            { "mimeType": "multipart/alternative", "parts": [
                { "mimeType": "text/plain", "filename": "",
                  "headers": [{ "name": "Content-Type", "value": "text/plain; charset=UTF-8" }],
                  "body": { "size": 9, "data": "SGVsbG8gQW5u" } },
                { "mimeType": "text/html", "filename": "", "body": { "size": 9, "data": "PHA-SGk8L3A-" } } ] },
            { "mimeType": "application/pdf", "filename": "report.pdf",
              "body": { "size": 52000, "attachmentId": "ANGjdJ" } } ] } });
    let m = parse_message(&v);
    assert_eq!(m.text, "Hello Ann");
    assert_eq!(
        (m.from.as_str(), m.to.as_str(), m.subject.as_str()),
        ("a@example.org", "b@example.org", "Report")
    );
    assert_eq!(
        m.attachments,
        vec![Attachment {
            name: "report.pdf".into(),
            mime: "application/pdf".into(),
            size: 52000
        }]
    );
}

#[test]
fn an_html_only_message_is_made_plain() {
    let v = json!({ "id": "x", "payload": { "mimeType": "text/html", "body": { "data": "PHA-SGk8L3A-" } } });
    assert_eq!(parse_message(&v).text, "Hi");
}

#[test]
fn an_api_error_is_put_in_words() {
    let mut host = FakeHost::default();
    host.answers.push((
        "https://gmail".into(),
        403,
        json!({ "error": { "message": "Gmail API has not been used" } }).to_string(),
    ));
    let e = labels(&mut host, "google/me").unwrap_err();
    assert!(e.starts_with("HTTP 403"), "{e}");
    assert!(e.contains("Gmail API has not been used"), "{e}");
}
