//! The plugin's state and its handlers' dispatch. `state.read` is Ollama's version first, which
//! says whether the server answers; then, when it does, its models and the models loaded now,
//! each on its own so a failure of one never hides the other; then what this plugin follows: who
//! started the server, a start under way, the download, the loads and the delete. The actions
//! (`handlers.rs`) and the timer that follows the long ones (`follow.rs`) work on this state.
//!
//! `state.read` answers `{ url, readAt, server, reason, version, models, modelsError, running,
//! runningError, origin, startedAt, starting, programMissing, download, loading, removing }`:
//! - `server`: `up`, `down` (nothing answers), `refused` (Papote's sandbox refused: the grant is
//!   missing) or `error` (something answered, not as Ollama does); `reason` says why when not up;
//! - `models` and `running`: the lists (`api.rs`), or `null` with `modelsError` / `runningError`;
//! - `origin`: `papote` (this plugin's run, started at `startedAt`), `outside`, `unknown` (the
//!   runs could not be listed: a view that does not act for the person), `null` when not up;
//! - `starting`: Papote started `ollama serve` and waits for it to answer; `programMissing`: the
//!   last start found no `ollama` on the `PATH`;
//! - `download`: the download followed (`download.rs`), or the last one ended, else `null`;
//!   `loading`: the models being loaded; `removing`: the model being deleted.

use crate::api::{self, BASE_URL, MAX_BODY, PS_URL, TAGS_URL, VERSION_URL};
use crate::download::{self, Download};
use crate::host::Host;
use crate::runs::{self, Origin};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};
use std::time::Duration;

/// The whole budget of the version's request.
pub const VERSION_TOTAL: Duration = Duration::from_secs(3);
/// The whole budget of each list's request.
pub const LIST_TOTAL: Duration = Duration::from_secs(5);
/// The timer that follows the long work, and its period.
pub const FOLLOW: &str = "follow";
pub const FOLLOW_MS: u32 = 1_000;

/// The prefix the runner puts on a refusal of its sandbox.
const SANDBOX_REFUSAL: &str = "refused by the Papote sandbox";
const JSON: &str = "application/json";

/// Where the server stands after the version's read.
pub(crate) enum Server {
    Up(String),
    Down(String),
    Refused(String),
    Error(String),
}

/// A run waited on: its id and since when (ms), with what it is about.
pub(crate) struct Watch {
    pub run: String,
    pub since: u64,
    pub what: String,
}

/// A load that outlasted its handler: the `ollama run <name>` started for it, since when, and
/// when the run was last seen alive (ms).
pub(crate) struct Load {
    pub name: String,
    pub run: String,
    pub since: u64,
    pub seen: u64,
}

pub struct Ollama {
    pub(crate) host: Box<dyn Host>,
    pub(crate) download: Option<Download>,
    /// The last download that ended, as the views draw it, until the next starts.
    pub(crate) ended: Option<Value>,
    /// `ollama serve` started, until Ollama answers.
    pub(crate) serve: Option<Watch>,
    /// The load followed, one at a time (one live run of [`runs::LOAD`]).
    pub(crate) loading: Option<Load>,
    /// A load no longer followed whose run may still live: Unload or Delete of its model stops it.
    pub(crate) left: Option<Load>,
    /// `ollama rm` under way: `what` is the model.
    pub(crate) removal: Option<Watch>,
    /// The last start found no `ollama` on the `PATH`.
    pub(crate) missing: bool,
    /// Whether the follow timer is set.
    pub(crate) following: bool,
}

impl Ollama {
    pub fn new(host: Box<dyn Host>) -> Self {
        Ollama {
            host,
            download: None,
            ended: None,
            serve: None,
            loading: None,
            left: None,
            removal: None,
            missing: false,
            following: false,
        }
    }

    fn state(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        Args::new(params)
            .only(&[])
            .map_err(RpcError::invalid_params)?;
        let read_at = self.host.now_ms();
        let server = self.server(VERSION_TOTAL);
        let up = matches!(server, Server::Up(_));
        let (server, reason, version) = match server {
            Server::Up(version) => ("up", None, Some(version)),
            Server::Down(why) => ("down", Some(why), None),
            Server::Refused(why) => ("refused", Some(why), None),
            Server::Error(why) => ("error", Some(why), None),
        };
        let (models, models_error, running, running_error) = if up {
            let (models, models_error) = split(self.list(TAGS_URL, "/api/tags", api::parse_tags));
            let (running, running_error) = split(self.list(PS_URL, "/api/ps", api::parse_ps));
            (models, models_error, running, running_error)
        } else {
            (None, None, None, None)
        };
        let listed = runs::list(self.host.as_mut()).ok();
        if let Some(listed) = &listed {
            self.restore(listed, out);
        }
        let origin = runs::origin(listed.as_deref());
        let started_at = match &origin {
            Origin::Papote { started_at, .. } => *started_at,
            _ => None,
        };
        let download = self
            .download
            .as_ref()
            .map(Download::to_json)
            .or_else(|| self.ended.clone());
        Ok(json!({
            "url": BASE_URL, "readAt": read_at, "server": server, "reason": reason, "version": version,
            "models": models, "modelsError": models_error, "running": running, "runningError": running_error,
            "origin": if up || matches!(origin, Origin::Papote { .. }) { Some(origin.word()) } else { None },
            "startedAt": started_at, "starting": self.serve.is_some(), "programMissing": self.missing,
            "download": download,
            "loading": self.loading.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
            "removing": self.removal.as_ref().map(|w| w.what.clone()),
        }))
    }

    /// The version's read within `total`, which says whether Ollama answers.
    pub(crate) fn server(&mut self, total: Duration) -> Server {
        match self.host.get(VERSION_URL, JSON, MAX_BODY, total) {
            Err(why) if why.starts_with(SANDBOX_REFUSAL) => Server::Refused(why),
            Err(why) => Server::Down(why),
            Ok((200, body)) => match api::parse_version(&body) {
                Ok(version) => Server::Up(version),
                Err(why) => Server::Error(why),
            },
            Ok((code, _)) => Server::Error(format!(
                "{BASE_URL}/api/version answered HTTP {code}: something other than Ollama may be listening there"
            )),
        }
    }

    pub(crate) fn list(
        &mut self,
        url: &str,
        path: &str,
        parse: fn(&[u8]) -> Result<Vec<Value>, String>,
    ) -> Result<Vec<Value>, String> {
        self.list_within(url, path, parse, LIST_TOTAL)
    }

    /// As [`Ollama::list`], within `total`.
    pub(crate) fn list_within(
        &mut self,
        url: &str,
        path: &str,
        parse: fn(&[u8]) -> Result<Vec<Value>, String>,
        total: Duration,
    ) -> Result<Vec<Value>, String> {
        let (code, body) = self.host.get(url, JSON, MAX_BODY, total)?;
        if code != 200 {
            return Err(format!("Ollama's {path} answered HTTP {code}"));
        }
        parse(&body)
    }

    /// Takes again the download the data file names, when this component did not start it (a
    /// reload, a crash): followed while its run lives; one that ended meanwhile is told at once,
    /// in the bell and the tab, and its file goes, so it is told once. A run the core no longer
    /// has (Papote restarted) leaves nothing to follow: the file goes.
    fn restore(&mut self, listed: &[Value], out: &mut Outbox) {
        if self.download.is_some() {
            return;
        }
        let Some(saved) = self.host.read_file(download::FILE).ok().flatten() else {
            return;
        };
        let found = Download::restored(&saved)
            .and_then(|d| runs::by_id(listed, &d.run).map(|r| (d, runs::is_live(r))));
        match found {
            Some((d, live)) => {
                self.download = Some(d);
                // Followed even when ended: a read that fails now is tried again at the next tick.
                self.follow(out);
                if !live {
                    self.tick_download(out);
                }
            }
            None => {
                let _ = self.host.write_file(download::FILE, None);
            }
        }
    }

    /// Sets the follow timer, once.
    pub(crate) fn follow(&mut self, out: &mut Outbox) {
        if !self.following {
            self.following = true;
            out.every(FOLLOW, FOLLOW_MS);
        }
    }

    /// Whether anything is followed.
    pub(crate) fn busy(&self) -> bool {
        self.download.is_some()
            || self.serve.is_some()
            || self.loading.is_some()
            || self.removal.is_some()
    }
}

/// A list's read as the answer's two fields: the list, or why there is none.
fn split(read: Result<Vec<Value>, String>) -> (Option<Vec<Value>>, Option<String>) {
    match read {
        Ok(list) => (Some(list), None),
        Err(why) => (None, Some(why)),
    }
}

impl papote_plugin_sdk::Plugin for Ollama {
    const NAME: &'static str = "ollama";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "state.read" => self.state(params, out),
            "catalogue.search" => self.search(params),
            "model.size" => self.size(params),
            "download.start" => self.start_download(params, out),
            "download.cancel" => self.cancel_download(params),
            "server.start" => self.start_server(params, out),
            "server.stop" => self.stop_server(params),
            "model.load" => self.load(params, out),
            "model.unload" => self.unload(params, out),
            "model.delete" => self.delete(params, out),
            _ => Err(RpcError::no_method(method)),
        }
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id == FOLLOW {
            self.tick(out);
        }
    }
}
