use super::*;

const MIXED: &str = "From: =?utf-8?Q?Ann_L=C3=A9a?= <ann@example.org>\r\n\
To: bob@example.org,\r\n carol@example.org\r\n\
Subject: Report\r\n\
Date: Tue, 1 Dec 2026 10:00:00 +0100\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"outer\"\r\n\
\r\n\
preamble\r\n\
--outer\r\n\
Content-Type: multipart/alternative; boundary=inner\r\n\
\r\n\
--inner\r\n\
Content-Type: text/plain; charset=iso-8859-1\r\n\
Content-Transfer-Encoding: quoted-printable\r\n\
\r\n\
Voici le rapport, caf=E9 compris.\r\n\
--inner\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>Voici le rapport</p>\r\n\
--inner--\r\n\
--outer\r\n\
Content-Type: application/pdf; name=\"old.pdf\"\r\n\
Content-Disposition: attachment; filename*=utf-8''r%C3%A9sum%C3%A9.pdf\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
SGVsbG8sIHdvcmxkIQ==\r\n\
--outer--\r\n\
epilogue\r\n";

#[test]
fn a_multipart_message_gives_its_plain_text_and_attachment_sizes() {
    let m = message("42", MIXED.as_bytes());
    assert_eq!(m.id, "42");
    assert_eq!(m.from, "Ann Léa <ann@example.org>");
    assert_eq!(m.to, "bob@example.org, carol@example.org");
    assert_eq!(m.subject, "Report");
    assert_eq!(m.text, "Voici le rapport, café compris.");
    assert_eq!(
        m.attachments,
        vec![Attachment {
            name: "résumé.pdf".into(),
            mime: "application/pdf".into(),
            size: 13
        }]
    );
}

#[test]
fn an_html_only_message_is_made_plain() {
    let raw = "Subject: Hi\nContent-Type: text/html\n\n<div>Hello&amp;bye</div>";
    let m = message("1", raw.as_bytes());
    assert_eq!(m.text, "Hello&bye");
    assert!(m.attachments.is_empty());
}

#[test]
fn a_message_with_no_mime_headers_is_plain_text() {
    let m = message("1", b"Subject: x\r\n\r\nJust text\r\n");
    assert_eq!(m.text, "Just text");
    let headers_only = message("2", b"Subject: only headers");
    assert_eq!(
        (headers_only.subject.as_str(), headers_only.text.as_str()),
        ("only headers", "")
    );
}

#[test]
fn parameters_read_quotes_and_continuations() {
    let (main, p) = params("Text/Plain; charset=\"UTF-8\"; format=flowed");
    assert_eq!(main, "text/plain");
    assert_eq!(param(&p, "charset"), Some("UTF-8"));
    let (_, p) = params("attachment; filename*0=\"long \"; filename*1=\"name.txt\"");
    assert_eq!(param(&p, "filename"), Some("long name.txt"));
    let (_, p) = params("inline; filename=\"a;b.txt\"");
    assert_eq!(param(&p, "filename"), Some("a;b.txt"));
}

#[test]
fn an_inline_text_after_the_body_and_a_forwarded_message_are_attachments() {
    let raw = "Content-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: text/plain\n\n\
               first\n--b\nContent-Type: text/plain\n\nsecond\n--b\n\
               Content-Type: message/rfc822\n\nSubject: inner\n\nhi\n--b--\n";
    let m = message("1", raw.as_bytes());
    assert_eq!(m.text, "first");
    let names: Vec<&str> = m.attachments.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["unnamed", "message.eml"]);
    assert_eq!(m.attachments[0].size, 6);
}
