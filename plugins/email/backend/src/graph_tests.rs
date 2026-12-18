use super::*;
use crate::host::fake::FakeHost;
use serde_json::json;

#[test]
fn folders_read_their_counts() {
    let v = json!({ "value": [
        { "id": "AAMk1", "displayName": "Inbox", "totalItemCount": 20, "unreadItemCount": 2 },
        { "displayName": "no id" } ] });
    assert_eq!(
        parse_folders(&v),
        vec![Folder {
            id: "AAMk1".into(),
            name: "Inbox".into(),
            total: Some(20),
            unread: Some(2)
        }]
    );
}

#[test]
fn a_search_is_quoted_and_a_list_without_one_is_newest_first() {
    let url = list_url("inbox", Some("invoice \"march\""), 10);
    assert!(
        url.starts_with("https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages?$top=10")
    );
    assert!(url.ends_with("&$search=%22invoice%20march%22"), "{url}");
    assert!(list_url("inbox", None, 5).ends_with("&$orderby=receivedDateTime%20desc"));
}

#[test]
fn only_a_next_page_of_this_api_is_taken_as_a_cursor() {
    assert!(cursor_ok(
        "https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages?$skip=10"
    ));
    for bad in [
        "https://evil.example/v1.0/me/mailFolders/x",
        "https://graph.microsoft.com/v1.0/users/other/messages",
        "https://graph.microsoft.com/v1.0/me/mailFolders/../../users",
    ] {
        assert!(!cursor_ok(bad), "{bad}");
    }
    let mut host = FakeHost::default();
    let e = list(
        &mut host,
        "microsoft/me",
        "inbox",
        None,
        5,
        Some("https://evil.example/"),
    )
    .unwrap_err();
    assert!(e.starts_with("cursor:"));
    assert!(host.sent.is_empty());
}

#[test]
fn a_page_reads_senders_and_the_next_link() {
    let v = json!({ "value": [{ "id": "m1", "subject": "Hi", "isRead": false, "hasAttachments": true,
        "receivedDateTime": "2026-12-01T09:00:00Z", "bodyPreview": "Hello",
        "from": { "emailAddress": { "name": "Ann", "address": "ann@example.org" } } }],
        "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages?$skip=1" });
    let page = parse_page(&v);
    let s = &page.messages[0];
    assert_eq!(
        (s.from.as_str(), s.unread, s.has_attachments),
        ("Ann <ann@example.org>", Some(true), Some(true))
    );
    assert!(page.next.unwrap().ends_with("$skip=1"));
}

#[test]
fn reading_asks_for_text_and_lists_attachments_without_their_content() {
    let mut host = FakeHost::default();
    let base = "https://graph.microsoft.com/v1.0/me/messages/AAMk%3D";
    host.answers.push((
        format!("{base}/attachments"),
        200,
        json!({ "value": [
        { "name": "a.pdf", "contentType": "application/pdf", "size": 1200 } ] })
        .to_string(),
    ));
    host.answers.push((format!("{base}?"), 200, json!({ "id": "AAMk=", "subject": "S",
        "hasAttachments": true, "body": { "contentType": "text", "content": "Line\r\n\r\n\r\nNext" },
        "from": { "emailAddress": { "address": "a@example.org" } },
        "toRecipients": [{ "emailAddress": { "name": "B", "address": "b@example.org" } },
                         { "emailAddress": { "name": "c@example.org", "address": "c@example.org" } }],
        "ccRecipients": [] }).to_string()));
    let m = read(&mut host, "microsoft/me", "AAMk=").unwrap();
    assert_eq!(m.text, "Line\n\nNext");
    assert_eq!(m.from, "a@example.org");
    assert_eq!(m.to, "B <b@example.org>, c@example.org");
    assert_eq!(m.attachments[0].size, 1200);
    let prefer = &host.sent[0].2;
    assert_eq!(
        prefer[0],
        (
            "Prefer".to_owned(),
            "outlook.body-content-type=\"text\"".to_owned()
        )
    );
    assert!(host.sent[1].0.contains("$select=name,contentType,size"));
}

#[test]
fn an_html_body_is_made_plain() {
    let v = json!({ "body": { "contentType": "html", "content": "<p>Hi</p>" } });
    assert_eq!(parse_message(&v).text, "Hi");
}
