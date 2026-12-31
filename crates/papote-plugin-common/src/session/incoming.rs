//! What the server writes to the client: replies to our requests, its own requests (answered
//! here), and its notifications (diagnostics, progress, status), kept on the [`Session`].
//!
//! The server is a program of the workspace's, so what it writes is not trusted: a reply to a
//! request not in flight is dropped, and the work it reports in progress is bounded.

use serde_json::{Value, json};

use super::{MAX_PROGRESS, Progress, Session};
use crate::paths;
use crate::server::Server;

impl<S: Server> Session<S> {
    /// Handles one message the server wrote.
    pub(super) fn dispatch(&mut self, message: Value) {
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let params = message.get("params").unwrap_or(&Value::Null);
        match (method, message.get("id")) {
            (Some(method), Some(id)) => {
                let pull = method == "workspace/configuration";
                // A lent configuration's pull, or the pull that returns it.
                let lent = if pull { self.take_lent() } else { None };
                let answer = match self.answer(&method, params, lent.as_ref()) {
                    Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                    Err((code, text)) => {
                        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } })
                    }
                };
                let _ = self.send(&answer);
                // The lent configuration served one pull: the server pulls the kept one back.
                if lent.is_some() {
                    let _ = self.notify(
                        "workspace/didChangeConfiguration",
                        json!({ "settings": null }),
                    );
                }
            }
            (Some(method), None) => self.notified(&method, params),
            (None, Some(id)) => self.replied(id.as_i64(), &message),
            (None, None) => {}
        }
    }

    /// A reply: kept for the request in flight, dropped when it answers one given up on, or
    /// none at all (a server that replies to what it was never asked cannot fill the memory).
    fn replied(&mut self, id: Option<i64>, message: &Value) {
        let Some(id) = id else { return };
        // Only the request in flight is answered: one given up on is never `next_id` again once
        // a new request is made, and `request` clears what came meanwhile.
        if id != self.next_id {
            return;
        }
        let reply = match message.get("error") {
            Some(error) => Err((
                error.get("code").and_then(Value::as_i64).unwrap_or(0),
                error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("no message")
                    .to_owned(),
            )),
            None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
        };
        self.replies.insert(id, reply);
    }

    /// The server's own requests; a pull gets `lent` when given, else the kept configuration.
    fn answer(
        &self,
        method: &str,
        params: &Value,
        lent: Option<&Value>,
    ) -> Result<Value, (i64, String)> {
        match method {
            "workspace/configuration" => {
                Ok(self.configuration(params, lent.unwrap_or(&self.config)))
            }
            "workspace/workspaceFolders" => {
                Ok(json!([{ "uri": paths::uri_of(&self.root), "name": "workspace" }]))
            }
            // Nothing applies an edit the person has not seen.
            "workspace/applyEdit" => Ok(
                json!({ "applied": false, "failureReason": format!("Papote's {} plugin applies no edit from the server", S::PLUGIN) }),
            ),
            "window/workDoneProgress/create"
            | "client/registerCapability"
            | "client/unregisterCapability"
            | "window/showMessageRequest" => Ok(Value::Null),
            _ => Err((-32601, format!("Papote does not answer {method}"))),
        }
    }

    /// `workspace/configuration`: `config` for our section (or no section), null for any other.
    fn configuration(&self, params: &Value, config: &Value) -> Value {
        let items = params
            .get("items")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        items
            .iter()
            .map(|item| {
                match (
                    S::CONFIG_SECTION,
                    item.get("section").and_then(Value::as_str),
                ) {
                    (Some(ours), Some(asked)) if ours == asked => config.clone(),
                    (Some(_), None) => config.clone(),
                    _ => Value::Null,
                }
            })
            .collect()
    }

    fn notified(&mut self, method: &str, params: &Value) {
        match method {
            "textDocument/publishDiagnostics" => self.published(params),
            "$/progress" => self.progressed(params),
            "experimental/serverStatus" if S::SERVER_STATUS => self.status_changed(params),
            _ => {}
        }
    }

    /// `textDocument/publishDiagnostics`: an empty list forgets the file's.
    fn published(&mut self, params: &Value) {
        let Some(uri) = params.get("uri").and_then(Value::as_str) else {
            return;
        };
        // A list for a text older than the one the server holds is stale.
        let version = params.get("version").and_then(Value::as_i64);
        let current = self
            .opened
            .values()
            .find(|o| o.uri == uri)
            .map(|o| o.version);
        if let (Some(v), Some(c)) = (version, current)
            && v < c
        {
            return;
        }
        self.fresh.insert(uri.to_owned());
        let items = params
            .get("diagnostics")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if items.is_empty() {
            self.diagnostics.remove(uri);
        } else {
            self.diagnostics.insert(uri.to_owned(), items);
        }
    }

    /// `$/progress`: work begun, reported on, or ended.
    fn progressed(&mut self, params: &Value) {
        let token = match params.get("token") {
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => return,
        };
        let value = params.get("value").unwrap_or(&Value::Null);
        match value.get("kind").and_then(Value::as_str) {
            Some("begin") => self.progress_begun(token, value),
            Some("report") => {
                if let Some(progress) = self.progress.get_mut(&token) {
                    progress.update(value);
                }
            }
            Some("end") => {
                self.progress.remove(&token);
            }
            _ => {}
        }
    }

    /// Work begun: kept, unless the server already has [`MAX_PROGRESS`] pieces under way and
    /// this is a new one (it is busy either way, and its list stays readable).
    fn progress_begun(&mut self, token: String, value: &Value) {
        if self.progress.len() >= MAX_PROGRESS && !self.progress.contains_key(&token) {
            return;
        }
        let progress = Progress {
            title: text_of(value, "title").unwrap_or_default(),
            message: text_of(value, "message"),
            percentage: value.get("percentage").and_then(Value::as_u64),
        };
        self.progress.insert(token, progress);
    }

    /// `experimental/serverStatus`: busy until quiescent, and its health when not `ok`.
    fn status_changed(&mut self, params: &Value) {
        self.quiescent = params
            .get("quiescent")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !self.quiescent {
            self.lent_works();
        }
        let health = params.get("health").and_then(Value::as_str).unwrap_or("ok");
        self.health = (health != "ok").then(|| {
            let message = params
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if message.is_empty() {
                health.to_owned()
            } else {
                format!("{health}: {message}")
            }
        });
    }
}

impl Progress {
    /// A `report`: the message and the percentage it gives replace the ones kept.
    fn update(&mut self, value: &Value) {
        if let Some(message) = text_of(value, "message") {
            self.message = Some(message);
        }
        if let Some(percentage) = value.get("percentage").and_then(Value::as_u64) {
            self.percentage = Some(percentage);
        }
    }
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}
