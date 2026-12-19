//! The files the server was told about, kept in step with the disk: `didOpen` the first time,
//! `didChange` and `didSave` when the text changed, `didClose` once the file is gone. The editor's
//! live slots give the unsaved text instead ([`Session::sync_text`]): the same, without `didSave`.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::json;

use super::{Failure, Opened, Session};
use crate::host::Host;
use crate::paths;
use crate::server::Server;

impl<S: Server> Session<S> {
    /// Tells the server the text of `path` (relative), as on disk now: `didOpen` the first
    /// time, `didChange` and `didSave` when it changed since. Answers its URI.
    pub fn sync(&mut self, host: &dyn Host, path: &str) -> Result<String, Failure> {
        let text = host.read(path).map_err(Failure::Error)?;
        self.sync_with(path, &text, true)
    }

    /// Tells the server `text` as the content of `path` (relative), the editor's unsaved text:
    /// `didOpen` the first time, `didChange` (the whole text, at the next version) when it is not
    /// what the server holds. No `didSave`: the disk is unchanged. Answers its URI. The next
    /// [`Self::sync`] puts the disk's text back if it differs.
    pub fn sync_text(&mut self, path: &str, text: &str) -> Result<String, Failure> {
        self.sync_with(path, text, false)
    }

    fn sync_with(&mut self, path: &str, text: &str, saved: bool) -> Result<String, Failure> {
        let language = S::language_id(path).map_err(Failure::Error)?;
        let hash = hash_of(text);
        match self.opened.get(path).cloned() {
            None => {
                let uri = paths::uri_of(&format!("{}/{path}", self.root));
                self.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": language, "version": 1, "text": text } }))?;
                self.fresh.remove(&uri);
                self.opened.insert(
                    path.to_owned(),
                    Opened {
                        uri: uri.clone(),
                        version: 1,
                        hash,
                    },
                );
                Ok(uri)
            }
            Some(opened) if opened.hash != hash => {
                let version = opened.version + 1;
                self.notify("textDocument/didChange", json!({ "textDocument": { "uri": opened.uri, "version": version }, "contentChanges": [{ "text": text }] }))?;
                if saved {
                    self.notify(
                        "textDocument/didSave",
                        json!({ "textDocument": { "uri": opened.uri } }),
                    )?;
                }
                self.fresh.remove(&opened.uri);
                self.opened.insert(
                    path.to_owned(),
                    Opened {
                        version,
                        hash,
                        ..opened.clone()
                    },
                );
                Ok(opened.uri)
            }
            Some(opened) => Ok(opened.uri),
        }
    }

    /// Whether the server has published diagnostics for `uri` since its text last changed.
    pub fn diagnosed(&self, uri: &str) -> bool {
        self.fresh.contains(uri)
    }

    /// Brings every file the server was told about in step with the disk, so an open file
    /// someone has changed since does not hide the change; a file gone is closed.
    pub fn refresh(&mut self, host: &dyn Host) -> Result<(), Failure> {
        let paths: Vec<String> = self.opened.keys().cloned().collect();
        for path in paths {
            if host.exists(&path) {
                self.sync(host, &path)?;
            } else if let Some(opened) = self.opened.remove(&path) {
                if S::FORGET_CLOSED_DIAGNOSTICS {
                    self.diagnostics.remove(&opened.uri);
                }
                self.fresh.remove(&opened.uri);
                self.notify(
                    "textDocument/didClose",
                    json!({ "textDocument": { "uri": opened.uri } }),
                )?;
            }
        }
        Ok(())
    }
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}
