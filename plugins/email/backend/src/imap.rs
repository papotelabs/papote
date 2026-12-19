//! A generic mail server over IMAP with implicit TLS (port 993), signed in with LOGIN and the
//! password kept as the plugin's own secret. **Read only**: a folder is opened with `EXAMINE`,
//! never `SELECT`, and a message is fetched with `BODY.PEEK`, so nothing is marked read; no
//! command that stores, copies, moves, expunges or appends is ever written.

use std::io::Write;

use crate::host::{Host, Stream};
use crate::imap_parse::{Part, Reader, Tok, astring, mutf7, tokens};
use crate::model::{Folder, Message, Page, Summary};
use crate::settings::Server;

/// The most bytes of one message a read fetches.
pub const MESSAGE_MAX: usize = 16 * 1024 * 1024;

pub struct Session {
    reader: Reader<Box<dyn Stream>>,
    next_tag: u32,
}

/// What a command answered: its untagged responses, as tokens.
pub type Untagged = Vec<Vec<Tok>>;

impl Session {
    /// Opens a session on `stream`: reads the server's greeting.
    pub fn start(stream: Box<dyn Stream>) -> Result<Session, String> {
        let mut s = Session {
            reader: Reader::new(stream),
            next_tag: 1,
        };
        let greeting = s.reader.response()?;
        if !greeting.starts_with(b"* OK") && !greeting.starts_with(b"* PREAUTH") {
            return Err(format!(
                "the server refused the connection: {}",
                said(&greeting)
            ));
        }
        Ok(s)
    }

    /// Sends one command made of `parts` and reads its responses up to its tagged answer. A
    /// literal waits for the server's `+`. An error holds the server's words, never the command.
    pub fn command(&mut self, parts: &[Part]) -> Result<Untagged, String> {
        let tag = format!("e{}", self.next_tag);
        self.next_tag += 1;
        let mut line = format!("{tag} ").into_bytes();
        let mut untagged = Vec::new();
        for part in parts {
            match part {
                Part::Text(t) => line.extend_from_slice(t.as_bytes()),
                Part::Literal(bytes) => {
                    line.extend_from_slice(format!("{{{}}}\r\n", bytes.len()).as_bytes());
                    self.write(&line)?;
                    line.clear();
                    loop {
                        let r = self.reader.response()?;
                        if r.starts_with(b"+") {
                            break;
                        }
                        if r.starts_with(tag.as_bytes()) {
                            return Err(format!("the server refused: {}", said(&r[tag.len()..])));
                        }
                        untagged.push(tokens(&r));
                    }
                    line.extend_from_slice(bytes);
                }
            }
        }
        line.extend_from_slice(b"\r\n");
        self.write(&line)?;
        loop {
            let r = self.reader.response()?;
            if r.starts_with(tag.as_bytes()) {
                let status = &r[tag.len()..];
                let status = status.strip_prefix(b" ").unwrap_or(status);
                if status.len() >= 2 && status[..2].eq_ignore_ascii_case(b"OK") {
                    return Ok(untagged);
                }
                return Err(format!("the server refused: {}", said(status)));
            }
            if r.starts_with(b"* BYE") {
                return Err(format!("the server ended the session: {}", said(&r)));
            }
            untagged.push(tokens(&r));
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stream = self.reader.get_mut();
        stream
            .write_all(bytes)
            .and_then(|()| stream.flush())
            .map_err(|e| format!("writing to the server: {e}"))
    }

    /// Signs in. The password is sent as a literal when it is not plain ASCII; an error never
    /// holds it.
    pub fn login(&mut self, user: &str, password: &str) -> Result<(), String> {
        let parts = [
            Part::Text("LOGIN ".into()),
            astring(user),
            Part::Text(" ".into()),
            astring(password),
        ];
        self.command(&parts).map(|_| ()).map_err(|e| {
            format!("signing in as {user} failed ({e}): check the user name and the password")
        })
    }

    /// Ends the session; its answer does not matter.
    pub fn logout(&mut self) {
        let _ = self.command(&[Part::Text("LOGOUT".into())]);
    }

    /// The folders that can be opened.
    pub fn folders(&mut self) -> Result<Vec<Folder>, String> {
        let answers = self.command(&[Part::Text("LIST \"\" \"*\"".into())])?;
        Ok(answers.iter().filter_map(|t| list_entry(t)).collect())
    }

    /// Opens `folder` read only (`EXAMINE`).
    pub fn examine(&mut self, folder: &str) -> Result<(), String> {
        self.command(&[Part::Text("EXAMINE ".into()), astring(folder)])
            .map(|_| ())
    }

    /// The UIDs of the open folder's messages, matching `query` (IMAP's `TEXT` search) if any.
    pub fn search(&mut self, query: Option<&str>) -> Result<Vec<u32>, String> {
        let parts = match query {
            None => vec![Part::Text("UID SEARCH ALL".into())],
            Some(q) if q.is_ascii() => vec![Part::Text("UID SEARCH TEXT ".into()), astring(q)],
            Some(q) => vec![
                Part::Text("UID SEARCH CHARSET UTF-8 TEXT ".into()),
                Part::Literal(q.as_bytes().to_vec()),
            ],
        };
        let answers = self.command(&parts)?;
        Ok(answers
            .iter()
            .filter(|t| {
                t.get(1)
                    .and_then(Tok::atom)
                    .is_some_and(|a| a.eq_ignore_ascii_case("SEARCH"))
            })
            .flat_map(|t| t[2..].iter().filter_map(|n| n.atom()?.parse().ok()))
            .collect())
    }

    /// `FETCH` of `uids` (a set such as `9,7,3`) with `items`: each message's data items.
    pub fn fetch(&mut self, uids: &str, items: &str) -> Result<Vec<Vec<Tok>>, String> {
        let answers = self.command(&[Part::Text(format!("UID FETCH {uids} ({items})"))])?;
        Ok(answers
            .into_iter()
            .filter(|t| {
                t.get(2)
                    .and_then(Tok::atom)
                    .is_some_and(|a| a.eq_ignore_ascii_case("FETCH"))
            })
            .filter_map(|mut t| match t.pop() {
                Some(Tok::List(items)) => Some(items),
                _ => None,
            })
            .collect())
    }
}

/// The server's words after the status, for an error: the line, cut and defused.
fn said(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let text = text.trim();
    crate::fence::defuse(&crate::text::cut(text, 200).0)
}

/// One `* LIST (flags) "/" name` as a folder; `None` for one that cannot be opened.
fn list_entry(t: &[Tok]) -> Option<Folder> {
    if !t.get(1)?.atom()?.eq_ignore_ascii_case("LIST") {
        return None;
    }
    let Tok::List(flags) = t.get(2)? else {
        return None;
    };
    if flags.iter().any(|f| {
        f.atom().is_some_and(|a| {
            a.eq_ignore_ascii_case("\\Noselect") || a.eq_ignore_ascii_case("\\NonExistent")
        })
    }) {
        return None;
    }
    let raw = t.get(4)?.text();
    Some(Folder {
        name: mutf7(&raw),
        id: raw,
        total: None,
        unread: None,
    })
}

/// The value after `name` in a FETCH's items (`UID`, `RFC822.SIZE`, `BODY[...]`): matched on
/// its start, so `BODY[]` finds `BODY[]<0>`.
pub fn item<'a>(items: &'a [Tok], name: &str) -> Option<&'a Tok> {
    items
        .chunks(2)
        .find(|p| {
            p[0].atom().is_some_and(|a| {
                a.len() >= name.len() && a[..name.len()].eq_ignore_ascii_case(name)
            })
        })
        .and_then(|p| p.get(1))
}

/// A message id this plugin gives: `<uid>:<folder>`.
pub fn message_id(uid: u32, folder: &str) -> String {
    format!("{uid}:{folder}")
}

/// A message id read back: the UID and the folder.
pub fn parse_id(id: &str) -> Result<(u32, &str), String> {
    let (uid, folder) = id
        .split_once(':')
        .ok_or("id: not a message id this tool gave for an IMAP server")?;
    let uid = uid
        .parse()
        .map_err(|_| "id: not a message id this tool gave for an IMAP server")?;
    if folder.is_empty() {
        return Err("id: names no folder".into());
    }
    Ok((uid, folder))
}

/// The newest `limit` of `uids` below `before` (a cursor), newest first, and the next cursor.
pub fn page_of(
    mut uids: Vec<u32>,
    limit: usize,
    before: Option<u32>,
) -> (Vec<u32>, Option<String>) {
    uids.sort_unstable_by(|a, b| b.cmp(a));
    uids.dedup();
    let rest: Vec<u32> = uids
        .into_iter()
        .filter(|u| before.is_none_or(|b| *u < b))
        .collect();
    let page: Vec<u32> = rest.iter().take(limit).copied().collect();
    let next = (rest.len() > page.len())
        .then(|| page.last().map(u32::to_string))
        .flatten();
    (page, next)
}

/// Signs in to `server` with its password secret: a session ready for commands.
pub fn open(host: &mut dyn Host, server: &Server) -> Result<Session, String> {
    let password = host.secret(&server.secret).map_err(|e| {
        format!(
            "{} has no password ({e}): set it in the Email plugin's settings",
            server.label()
        )
    })?;
    let stream = host.connect(&server.host, server.port)?;
    let mut session = Session::start(stream)?;
    session.login(&server.user, &password)?;
    Ok(session)
}

pub fn folders(host: &mut dyn Host, server: &Server) -> Result<Vec<Folder>, String> {
    let mut s = open(host, server)?;
    let folders = s.folders();
    s.logout();
    folders
}

pub fn list(
    host: &mut dyn Host,
    server: &Server,
    folder: &str,
    query: Option<&str>,
    limit: u32,
    cursor: Option<&str>,
) -> Result<Page, String> {
    let before = match cursor {
        Some(c) => Some(
            c.parse::<u32>()
                .map_err(|_| "cursor: not a cursor this tool gave for an IMAP server")?,
        ),
        None => None,
    };
    let mut s = open(host, server)?;
    let page = list_in(&mut s, folder, query, limit as usize, before);
    s.logout();
    page
}

fn list_in(
    s: &mut Session,
    folder: &str,
    query: Option<&str>,
    limit: usize,
    before: Option<u32>,
) -> Result<Page, String> {
    s.examine(folder)?;
    let (uids, next) = page_of(s.search(query)?, limit, before);
    if uids.is_empty() {
        return Ok(Page {
            messages: Vec::new(),
            next: None,
        });
    }
    let set: Vec<String> = uids.iter().map(u32::to_string).collect();
    let fetched = s.fetch(
        &set.join(","),
        "UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)]",
    )?;
    let mut messages: Vec<(u32, Summary)> = fetched
        .iter()
        .filter_map(|items| summary(items, folder))
        .collect();
    messages.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(Page {
        messages: messages.into_iter().map(|(_, s)| s).collect(),
        next,
    })
}

fn summary(items: &[Tok], folder: &str) -> Option<(u32, Summary)> {
    let uid: u32 = item(items, "UID")?.atom()?.parse().ok()?;
    let head = item(items, "BODY[")
        .and_then(Tok::bytes)
        .unwrap_or_default();
    let (headers, _) = crate::mime::Headers::parse(head);
    let seen = match item(items, "FLAGS") {
        Some(Tok::List(flags)) => Some(
            flags
                .iter()
                .any(|f| f.atom().is_some_and(|a| a.eq_ignore_ascii_case("\\Seen"))),
        ),
        _ => None,
    };
    Some((
        uid,
        Summary {
            id: message_id(uid, folder),
            from: headers.text("from"),
            subject: headers.text("subject"),
            date: headers.text("date"),
            unread: seen.map(|s| !s),
            has_attachments: None,
            snippet: String::new(),
        },
    ))
}

pub fn read(host: &mut dyn Host, server: &Server, id: &str) -> Result<Message, String> {
    let (uid, folder) = parse_id(id)?;
    let mut s = open(host, server)?;
    let message = read_in(&mut s, uid, folder, id);
    s.logout();
    message
}

fn read_in(s: &mut Session, uid: u32, folder: &str, id: &str) -> Result<Message, String> {
    s.examine(folder)?;
    let fetched = s.fetch(
        &uid.to_string(),
        &format!("UID RFC822.SIZE BODY.PEEK[]<0.{MESSAGE_MAX}>"),
    )?;
    let items = fetched
        .iter()
        .find(|i| item(i, "UID").and_then(Tok::atom) == Some(uid.to_string().as_str()))
        .ok_or_else(|| {
            format!("no message {uid} in {folder}: it may have been moved or deleted")
        })?;
    let raw = item(items, "BODY[")
        .and_then(Tok::bytes)
        .unwrap_or_default();
    let mut message = crate::mime::message(id, raw);
    let size: usize = item(items, "RFC822.SIZE")
        .and_then(Tok::atom)
        .and_then(|a| a.parse().ok())
        .unwrap_or(0);
    if size > MESSAGE_MAX {
        message.text.push_str(&format!(
            "\n\n[The message is {size} bytes; only its first {MESSAGE_MAX} were read, so the last attachments may be missing or cut.]"
        ));
    }
    Ok(message)
}

#[cfg(test)]
#[path = "imap_tests.rs"]
mod tests;
