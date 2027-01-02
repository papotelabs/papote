//! The tab's actions. Each is quick (a handler has 15 s): what lasts longer (the download, a start
//! waiting for Ollama to answer, a slow load, a delete) is started here and followed by the timer
//! (`follow.rs`), which tells the views. A failure is an error whose message is a sentence for the
//! person; a name is checked before it is put in a URL, a body or a program's arguments.
//!
//! - `catalogue.search { query }` → `{ state: "results" | "none" | "unreadable", results, reason }`
//! - `model.size { name }` → `{ name, found, size, page }`: the tag's size from the registry
//! - `download.start { name, update? }` → the download (`download.rs`); `download.cancel {}`
//! - `server.start {}` → `{ starting }`; `server.stop {}`, only for the Ollama this workspace started
//! - `model.load`, `model.unload` and `model.delete`: in `loads.rs`

use crate::api::{self, TAGS_URL};
use crate::catalogue::{self, MAX_PAGE};
use crate::download::{self, Download};
use crate::names::{self, ModelRef};
use crate::plugin::{LIST_TOTAL, Ollama, Server, Watch};
use crate::registry::{self, Manifest};
use crate::runs::{self, Origin};
use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};
use std::time::Duration;

/// How long ollama.com and the registry may take.
const WEB_TOTAL: Duration = Duration::from_secs(10);
/// How long the check that Ollama answers may take before a start.
const UP_CHECK: Duration = Duration::from_secs(2);

pub(crate) fn name_arg(params: &Value) -> Result<String, RpcError> {
    let args = Args::new(params);
    args.only(&["name", "update"])
        .map_err(RpcError::invalid_params)?;
    Ok(args
        .string("name")
        .map_err(RpcError::invalid_params)?
        .trim()
        .to_owned())
}

fn no_args(params: &Value) -> Result<(), RpcError> {
    Args::new(params)
        .only(&[])
        .map_err(RpcError::invalid_params)
}

/// The message of Ollama's error answer, or the status.
pub(crate) fn ollama_error(code: u16, body: &[u8]) -> String {
    let said = serde_json::from_slice::<Value>(body).ok().and_then(|v| {
        v["error"]
            .as_str()
            .map(|e| crate::text::cut(&crate::text::clean(e), 300))
    });
    said.unwrap_or_else(|| format!("Ollama answered HTTP {code}"))
}

/// Whether a request ran out of time (the SDK's words), rather than failed.
pub(crate) fn timed_out(why: &str) -> bool {
    why.contains("within")
}

impl Ollama {
    /// The manifest of `model` on the registry: `None` when the registry knows no such tag.
    pub(crate) fn manifest(&mut self, model: &ModelRef) -> Result<Option<Manifest>, String> {
        match self.host.get(
            &model.manifest_url(),
            registry::ACCEPT,
            registry::MAX_MANIFEST,
            WEB_TOTAL,
        ) {
            Ok((200, body)) => registry::parse(&body).map(Some),
            Ok((404, _)) => Ok(None),
            Ok((code, _)) => Err(format!("registry.ollama.ai answered HTTP {code}")),
            Err(why) => Err(format!("registry.ollama.ai could not be reached: {why}")),
        }
    }

    pub(crate) fn search(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["query"]).map_err(RpcError::invalid_params)?;
        let url = names::search_url(args.string("query").map_err(RpcError::invalid_params)?)
            .map_err(RpcError::invalid_params)?;
        let page = match self.host.get(&url, "text/html", MAX_PAGE, WEB_TOTAL) {
            Ok((200, body)) => catalogue::parse(&body),
            Ok((code, _)) => Err(format!("ollama.com answered HTTP {code}")),
            Err(why) => Err(format!("ollama.com could not be reached: {why}")),
        };
        Ok(match page {
            Ok(list) if list.is_empty() => {
                json!({ "state": "none", "results": [], "reason": null })
            }
            Ok(list) => {
                json!({ "state": "results", "results": list.iter().map(catalogue::Entry::to_json).collect::<Vec<_>>(), "reason": null })
            }
            Err(why) => json!({ "state": "unreadable", "results": [], "reason": why }),
        })
    }

    pub(crate) fn size(&mut self, params: &Value) -> Result<Value, RpcError> {
        let model = ModelRef::parse(&name_arg(params)?).map_err(RpcError::invalid_params)?;
        let found = self.manifest(&model).map_err(RpcError::failed)?;
        Ok(
            json!({ "name": model.full(), "found": found.is_some(), "size": found.map(|m| m.total()), "page": model.page_url() }),
        )
    }

    /// The names Ollama lists now, read within `total`: an action on a model takes only one of them.
    pub(crate) fn local(&mut self, name: &str, total: Duration) -> Result<(), RpcError> {
        let models = self
            .list_within(TAGS_URL, "/api/tags", api::parse_tags, total)
            .map_err(RpcError::failed)?;
        if names::is_local_name(name) && models.iter().any(|m| m["name"] == name) {
            Ok(())
        } else {
            Err(RpcError::invalid_params(format!(
                "Ollama has no model {name} on this computer."
            )))
        }
    }

    pub(crate) fn start_download(
        &mut self,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        let name = name_arg(params)?;
        let update = Args::new(params)
            .flag("update")
            .map_err(RpcError::invalid_params)?;
        if let Some(d) = &self.download {
            return Err(RpcError::failed(format!(
                "{} is downloading: one download at a time.",
                d.model
            )));
        }
        // A new model is named as the registry does; an update takes a name Ollama lists.
        let (model, layers) = match ModelRef::parse(&name) {
            Ok(model) => {
                let layers = self
                    .manifest(&model)
                    .ok()
                    .flatten()
                    .map(|m| m.layers)
                    .unwrap_or_default();
                (if update { name.clone() } else { model.full() }, layers)
            }
            Err(why) if !update => return Err(RpcError::invalid_params(why)),
            Err(_) => (name.clone(), Vec::new()),
        };
        if update {
            self.local(&model, LIST_TOTAL)?;
        }
        let record = runs::start(self.host.as_mut(), runs::PULL, &["pull", &model])
            .map_err(RpcError::failed)?;
        let run = record["id"]
            .as_str()
            .ok_or_else(|| RpcError::failed("The core answered no run."))?
            .to_owned();
        let d = Download::new(run, model, update, layers);
        // Kept so a component started again follows it; without the file it is still followed now.
        if let Err(why) = self.host.write_file(download::FILE, Some(&d.saved())) {
            eprintln!("ollama: could not keep the download: {why}");
        }
        let answer = d.to_json();
        self.ended = None;
        self.download = Some(d);
        self.follow(out);
        Ok(answer)
    }

    pub(crate) fn cancel_download(&mut self, params: &Value) -> Result<Value, RpcError> {
        no_args(params)?;
        let Some(run) = self.download.as_ref().map(|d| d.run.clone()) else {
            return Ok(json!({ "cancelled": false }));
        };
        // Cancelled only once the stop is done and the pull had not already succeeded: a stop
        // that failed leaves the download as it was, and one done stays done.
        let record = runs::stop(self.host.as_mut(), &run).map_err(RpcError::failed)?;
        if record["state"] == "succeeded" {
            return Ok(json!({ "cancelled": false }));
        }
        let Some(d) = self.download.as_mut() else {
            return Ok(json!({ "cancelled": false }));
        };
        d.cancelled = true;
        let saved = d.saved();
        if let Err(why) = self.host.write_file(download::FILE, Some(&saved)) {
            eprintln!("ollama: could not keep the cancel: {why}");
        }
        Ok(json!({ "cancelled": true }))
    }

    pub(crate) fn start_server(
        &mut self,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        no_args(params)?;
        if self.serve.is_some() {
            return Ok(json!({ "starting": true }));
        }
        if matches!(self.server(UP_CHECK), Server::Up(_)) {
            return Ok(json!({ "starting": false }));
        }
        // An earlier `ollama serve` of Papote's that never answered holds the port: stopped first.
        if let Ok(listed) = runs::list(self.host.as_mut())
            && let Some(id) = runs::live(&listed, runs::SERVE).and_then(|r| r["id"].as_str())
        {
            let id = id.to_owned();
            runs::stop(self.host.as_mut(), &id).map_err(RpcError::failed)?;
        }
        let record = match runs::start(self.host.as_mut(), runs::SERVE, &["serve"]) {
            Ok(record) => record,
            Err(why) => {
                self.missing = why.contains("not found on your PATH");
                return Err(RpcError::failed(why));
            }
        };
        self.missing = false;
        let since = self.host.now_ms();
        self.serve = Some(Watch {
            run: record["id"].as_str().unwrap_or_default().to_owned(),
            since,
            what: String::new(),
        });
        self.follow(out);
        Ok(json!({ "starting": true }))
    }

    pub(crate) fn stop_server(&mut self, params: &Value) -> Result<Value, RpcError> {
        no_args(params)?;
        let listed = runs::list(self.host.as_mut()).map_err(RpcError::failed)?;
        let Origin::Papote { run, .. } = runs::origin(Some(&listed)) else {
            return Err(RpcError::failed(
                "This Ollama was not started from this workspace (another workspace of Papote's may have started it), so it is not stopped from here.",
            ));
        };
        self.serve = None;
        runs::stop(self.host.as_mut(), &run).map_err(RpcError::failed)?;
        Ok(json!({ "stopped": true }))
    }
}
