//! What the three backends answer, in one shape: a folder, a message's summary in a list, and a
//! message read whole (headers, text, and its attachments by name and size, never their content).

use serde_json::{Value, json};

/// The most characters of a body a read answers by default, and at most.
pub const BODY_DEFAULT: usize = 20_000;
pub const BODY_MAX: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Folder {
    /// What `list_messages` takes as `folder`.
    pub id: String,
    pub name: String,
    pub total: Option<u64>,
    pub unread: Option<u64>,
}

impl Folder {
    pub fn to_json(&self) -> Value {
        let mut v = json!({ "id": self.id, "name": self.name });
        if let Some(n) = self.total {
            v["total"] = json!(n);
        }
        if let Some(n) = self.unread {
            v["unread"] = json!(n);
        }
        v
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    /// What `read_message` takes as `id`.
    pub id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub unread: Option<bool>,
    pub has_attachments: Option<bool>,
    pub snippet: String,
}

impl Summary {
    pub fn to_json(&self) -> Value {
        let mut v = json!({ "id": self.id, "from": self.from, "subject": self.subject,
            "date": self.date });
        if let Some(u) = self.unread {
            v["unread"] = json!(u);
        }
        if let Some(a) = self.has_attachments {
            v["hasAttachments"] = json!(a);
        }
        if !self.snippet.is_empty() {
            v["snippet"] = json!(self.snippet);
        }
        v
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    /// In bytes, as the server or the decoded part says.
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message {
    pub id: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    /// The body as plain text (HTML made plain).
    pub text: String,
    pub attachments: Vec<Attachment>,
}

impl Message {
    /// The message as an answer, its text cut at `max` characters.
    pub fn to_json(&self, max: usize) -> Value {
        let (text, cut) = crate::text::cut(&self.text, max);
        let attachments: Vec<Value> = self
            .attachments
            .iter()
            .map(|a| json!({ "name": a.name, "type": a.mime, "size": a.size }))
            .collect();
        let mut v = json!({ "id": self.id, "from": self.from, "to": self.to, "subject": self.subject,
            "date": self.date, "text": text, "attachments": attachments });
        if !self.cc.is_empty() {
            v["cc"] = json!(self.cc);
        }
        if cut {
            v["textCut"] = json!(format!(
                "the text holds {} characters; {max} shown (maxChars raises it, up to {BODY_MAX})",
                self.text.chars().count()
            ));
        }
        v
    }
}

/// One page of a list: the summaries and the cursor of the next page, if any.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub messages: Vec<Summary>,
    pub next: Option<String>,
}

impl Page {
    pub fn to_json(&self) -> Value {
        let list: Vec<Value> = self.messages.iter().map(Summary::to_json).collect();
        let mut v = json!({ "messages": list });
        if let Some(n) = &self.next {
            v["next"] = json!(n);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_body_is_cut_and_says_so() {
        let m = Message {
            id: "1".into(),
            text: "abcdef".into(),
            attachments: vec![Attachment {
                name: "a.pdf".into(),
                mime: "application/pdf".into(),
                size: 9,
            }],
            ..Message::default()
        };
        let v = m.to_json(3);
        assert_eq!(v["text"], "abc");
        assert!(
            v["textCut"]
                .as_str()
                .unwrap()
                .contains("holds 6 characters")
        );
        assert_eq!(
            v["attachments"][0],
            json!({ "name": "a.pdf", "type": "application/pdf", "size": 9 })
        );
        assert!(v.get("cc").is_none());
        assert!(m.to_json(10).get("textCut").is_none());
    }

    #[test]
    fn optional_fields_are_left_out_when_unknown() {
        let s = Summary {
            id: "x".into(),
            ..Summary::default()
        };
        assert_eq!(
            s.to_json(),
            json!({ "id": "x", "from": "", "subject": "", "date": "" })
        );
        let f = Folder {
            id: "i".into(),
            name: "Inbox".into(),
            total: Some(3),
            unread: None,
        };
        assert_eq!(
            f.to_json(),
            json!({ "id": "i", "name": "Inbox", "total": 3 })
        );
        let p = Page {
            messages: vec![],
            next: Some("n".into()),
        };
        assert_eq!(p.to_json(), json!({ "messages": [], "next": "n" }));
    }
}
