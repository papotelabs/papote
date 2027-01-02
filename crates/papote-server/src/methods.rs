//! The JSON-RPC methods: `sub`, `unsub` and the routing of every other method to the module
//! that owns its namespace. Each request runs in its own task (`connection.rs`), so a slow one
//! never holds up the next.

use crate::error_data::{NotFoundData, WorkspaceDeleteRefusalData, data};
use crate::hub::{ConnId, Hub, Outbox, SubStep};
use crate::rpc::{Request, RpcError, TopicParams, codes, parse_params, response, to_json};
use crate::secret_methods::SecretsRefusalData;
use papote_core::conflict::{ConflictData, ConflictReason};
use papote_core::engine::{Engine, EngineError};
use papote_core::plugin::activity_log::ActivityLog;
use papote_core::plugin::gateway::PluginGateway;
use papote_core::secret_store::SecretsRefusal;
use papote_core::view::Topic;
use serde_json::{Value, json};
use std::sync::Arc;

/// Most times one `sub` loads its topic's snapshot before it gives up (`-32603`).
const MAX_LOADS: u32 = 3;

/// What the methods act on.
pub struct App {
    /// The core.
    pub engine: Arc<Engine>,
    /// The engine's clock, for what the server dates outside the engine (a source check's
    /// `lastChecked`), so a test can fix it there too.
    pub clock: Arc<dyn papote_core::time::Clock>,
    /// The topics; also the engine's event sink.
    pub hub: Arc<Hub>,
    /// The way to plugins for the `plugin.*` methods and the plugins topic. It holds the same
    /// `Arc<dyn PluginHost>` the engine calls tools through; the server never holds the host.
    pub plugins: PluginGateway,
    /// What the workspaces' plugins reached or were refused: the `workspace/<slug>/activity`
    /// topic and `activity.list`. The plugin host feeds it through an
    /// [`papote_core::plugin::activity_log::ActivitySink`].
    pub activity: Arc<ActivityLog>,
    /// Writes [`App::activity`] to its store in batches and answers `activity.list` from it.
    /// Started by [`crate::activity_writer::ActivityWriter::start`] before plugins run.
    pub activity_writer: Arc<crate::activity_writer::ActivityWriter>,
    /// The background activities running now: the topic `background` and the `background.*`
    /// methods. The plugin host declares into the same, and so does the server's own long work
    /// ([`App::in_background`]).
    pub background: Arc<papote_core::background::BackgroundRegistry>,
    /// The person's own key bindings, for the `keys.*` methods. Instance-wide: the same in
    /// every workspace.
    pub keymap: papote_core::keymap::Keymap,
    /// Plugin settings, for the `plugin.settings*` methods: the files in the workspace folders
    /// (through the host) and the approvals in the person's store.
    pub settings: papote_core::plugin::settings::service::SettingsService,
    /// The plugins' view state, for the `plugin.state.*` methods: kept in the person's store.
    pub view_state: papote_core::plugin::view_state::ViewStateService,
    /// Settings › Providers & models: the provider list, Detect and the default, for the
    /// `providers.*` methods. It owns the engine's replaceable provider set.
    pub providers: Arc<crate::provider_admin::ProviderAdmin>,
    /// The person's bell, for the `notifications.*` methods; the engine raises into the same.
    pub notifications: Arc<papote_core::notification::Notifications>,
    /// Web Push to a remote backend's browsers, for the `push.*` methods; the bell's new
    /// entries reach it.
    pub push: crate::push::Push,
    /// The secret store, for the `secrets.*` methods and the topic `secrets`; also what the
    /// engine and the runners read secrets from.
    pub secrets: Arc<papote_core::secret_store::service::SecretService>,
    /// The MCP links, for the `mcp.*` methods and the topic `mcpLinks`.
    pub links: crate::mcp_links::McpLinks,
    /// The connected accounts, for the `accounts.*` methods and the topic `accounts`; the lock
    /// of the secret store forgets their cached tokens.
    pub accounts: Arc<crate::accounts::ConnectedAccounts>,
    /// The installed plugins, for `plugin.installed`; `None` without an app data folder.
    pub installed: Option<crate::installed_methods::InstalledPlugins>,
    /// The saved plugin sources, for `plugin.sources` and its changes; `None` without an app
    /// data folder.
    pub sources: Option<crate::sources_methods::PluginSources>,
    /// The install plans shown and not yet confirmed, with their unpacked packages.
    pub installs: Arc<crate::install_pending::PendingInstalls>,
    /// The experimental flags (Settings › Experimental), for `experimental.*` and the gates of
    /// the features behind them; the same as [`crate::sources_methods::PluginSources`] holds.
    pub experimental: Arc<crate::experimental::Experimental>,
    /// The Papote-wide settings of this computer (Settings › General), for `general.*` and
    /// where `papote.create_workspace` puts a new workspace's folder.
    pub general: Arc<crate::general::General>,
    /// The streams of browser pages' frames, for the `screencast.*` methods (Browser plugin,
    /// piece 9); refuses every stream without a browser.
    pub screencasts: crate::screencast_methods::Streams,
    /// The core's terminals (Terminal plugin): the registry of each workspace's sessions the
    /// plugins' `terminal.*` requests use, for the `pty.*` wire of the widgets
    /// (`Terminals::existing`); `None` without the plugin runner.
    pub terminals: Option<Arc<papote_plugin_host::Terminals>>,
    /// The terminal widgets' streams of those sessions, for the `pty.*` methods.
    pub pty: crate::pty_methods::PtyStreams,
    /// What the person's window reported to its console, for `windowConsole.report`; the engine
    /// reads the same for `papote.window_console`. In memory only.
    pub window_console: Arc<papote_core::window_console::WindowConsole>,
    /// The file watches views asked for (`fs.watch`), ended with their connection.
    pub watches: crate::fs_watch::FsWatches,
    /// The automations plugins list, for the person's `automation.*` methods; the plugin host
    /// answers the plugins' own requests from the same.
    pub automations: Arc<papote_core::automation::Automations>,
    /// What decides when those automations run and gives each run a place; bound to
    /// [`App::automations`] as what starts a run. [`App::start_automations`] starts its timer.
    pub automation_scheduler: Arc<crate::automation_scheduler::Scheduler>,
    /// Phone pairing, for the `phone.*` methods: the LAN listener of a local sidecar, or the
    /// pairing of a remote backend. Set up by the binary ([`crate::phone::Phone::configure`]).
    pub phone: crate::phone::Phone,
}

impl From<EngineError> for RpcError {
    fn from(e: EngineError) -> Self {
        let (code, data) = match &e {
            EngineError::NotFound { reason, .. } => {
                (codes::NOT_FOUND, data(&NotFoundData { reason: *reason }))
            }
            EngineError::Invalid(_) => (codes::INVALID_PARAMS, None),
            EngineError::InvalidField { field, .. } => (
                codes::INVALID_PARAMS,
                data(&crate::error_data::InvalidFieldData { field: *field }),
            ),
            EngineError::Conflict(_) => (codes::CONFLICT, None),
            EngineError::Ended => (
                codes::CONFLICT,
                data(&ConflictData {
                    reason: ConflictReason::Ended,
                }),
            ),
            EngineError::WorkspaceRunning { conversations, .. } => (
                codes::CONFLICT,
                data(&WorkspaceDeleteRefusalData::Running {
                    conversations: conversations.clone(),
                }),
            ),
            EngineError::FolderNotTrashed { message, .. } => (
                codes::CONFLICT,
                data(&WorkspaceDeleteRefusalData::Folder {
                    message: message.clone(),
                }),
            ),
            // The same `-32002` / `locked` the `mcp.*` and `secrets.*` methods answer.
            EngineError::SecretStoreLocked => (
                codes::CONFLICT,
                data(&SecretsRefusalData {
                    reason: SecretsRefusal::Locked,
                }),
            ),
            // The filler's refusal, for the dialog: `reason` and `message`.
            EngineError::EndRefused(refusal) => (codes::CONFLICT, data(refusal)),
            // As `plugin.call` answers a failing plugin.
            EngineError::Plugin(p) => return p.clone().into(),
            EngineError::Busy => (codes::BUSY, None),
            EngineError::Store(_) => (codes::INTERNAL, None),
            // Not the server's fault: the person may retry or pick another model.
            EngineError::Provider(_) => (codes::CONFLICT, None),
        };
        RpcError {
            code,
            message: e.to_string(),
            data,
        }
    }
}

impl App {
    /// Handles one request after `hello`. Returns `None` when the response was already sent
    /// (`sub` sends its own, so that it precedes the topic's next patch).
    pub async fn call(
        &self,
        conn: ConnId,
        outbox: &Outbox,
        req: &Request,
    ) -> Option<Result<Value, RpcError>> {
        match req.method.as_str() {
            "sub" => self.sub(conn, outbox, req).await,
            // Its frames go to this connection's outbox.
            m if m.starts_with("screencast.") => {
                let p = req.params.clone();
                let answer = self.call_screencast_method(conn, outbox, m, p).await;
                Some(answer.unwrap_or_else(|| {
                    Err(RpcError::new(
                        codes::METHOD_NOT_FOUND,
                        format!("unknown method {m}"),
                    ))
                }))
            }
            // Its output goes to this connection's outbox; `pty.attach` answers first itself.
            m if m.starts_with("pty.") => self.call_pty_method(conn, outbox, req).await,
            // Its progress goes to this connection's outbox, before its answer.
            "plugin.call" => Some(self.plugin_call(outbox, req).await),
            other => Some(self.call_simple(conn, other, req).await),
        }
    }

    /// Routes a method by its namespace, the part before the first `.`, to the one module that
    /// owns it. `plugin.settings*` belong to the settings module, the rest of `plugin.*` and
    /// `link.*` to the plugin module.
    async fn call_simple(
        &self,
        conn: ConnId,
        method: &str,
        req: &Request,
    ) -> Result<Value, RpcError> {
        let p = req.params.clone();
        let namespace = method.split_once('.').map_or(method, |(ns, _)| ns);
        let routed = match namespace {
            "unsub" if method == "unsub" => Some(self.unsub(conn, p)),
            "conversation" if method == papote_core::plugin::plugin_asks::PROPOSE => {
                Some(self.conversation_propose(p).await)
            }
            "conversation" if crate::plugin_start_methods::handles(method) => {
                Some(self.call_plugin_start_method(method, p).await)
            }
            "plugin" if method == crate::plugin_asks_methods::PLUGIN_NOTIFY_METHOD => {
                Some(self.plugin_notify(p).await)
            }
            "conversation" | "card" => self.call_conversation_method(method, p).await,
            "settings" => self.call_core_settings_method(method, p).await,
            "workspace" => self.call_workspace_method(method, p).await,
            "attachment" => self.call_attachment_method(method, p).await,
            "notifications" => self.call_notification_method(method, p).await,
            "push" => self.push.call(conn, method, p).await,
            "windowConsole" => self.call_window_console_method(method, p).await,
            "activity" => self.call_activity_method(method, p).await,
            "automation" => self.call_automation_method(method, p).await,
            "background" => self.call_background_method(method, conn, p).await,
            "keys" => self.call_keys_method(method, p).await,
            "prepared" => self.call_prepared_method(method, p).await,
            "providers" => self.call_provider_method(method, p).await,
            "fs" if method == "fs.watch" || method == "fs.unwatch" => {
                self.call_fs_watch_method(method, conn, p).await
            }
            "fs" => self.call_fs_method(method, p).await,
            "secrets" => self.call_secret_method(method, p).await,
            "mcp" => self.call_mcp_method(method, p).await,
            "accounts" => self.call_account_method(method, p).await,
            "experimental" => self.call_experimental_method(method, p).await,
            "phone" => self.call_phone_method(method, p).await,
            "general" => self.call_general_method(method, p).await,
            "plugin" if method.starts_with("plugin.settings") => {
                self.call_settings_method(method, p).await
            }
            "plugin" if method.starts_with("plugin.state.") => {
                self.call_view_state_method(method, p).await
            }
            "plugin" | "link" => self.call_plugin_method(method, conn, p).await,
            _ => None,
        };
        routed.unwrap_or_else(|| {
            Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {method:?}"),
            ))
        })
    }

    fn unsub(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: TopicParams = parse_params(params)?;
        let topic = parse_topic(&p.topic)?;
        self.hub.detach(&topic, conn);
        Ok(json!({}))
    }

    async fn sub(
        &self,
        conn: ConnId,
        outbox: &Outbox,
        req: &Request,
    ) -> Option<Result<Value, RpcError>> {
        let topic = match parse_params::<TopicParams>(req.params.clone())
            .and_then(|p| parse_topic(&p.topic))
        {
            Ok(t) => t,
            Err(e) => return Some(Err(e)),
        };
        let name = topic.to_string();
        let mut loads = 0;
        loop {
            let step = self.hub.sub_step(&topic, conn, outbox, |seq, snapshot| {
                response(
                    &req.id,
                    Ok(json!({ "topic": name, "seq": seq, "snapshot": snapshot })),
                )
            });
            match step {
                SubStep::Attached => return None,
                // Another `sub` loads it: once it is done (or failed), the next step.
                SubStep::Wait(mut done) => {
                    let _ = done.changed().await;
                }
                // Loaded, yet gone again (a last `unsub`, a patch that did not apply, a stream
                // too fast for the load): loaded again, a few times at most.
                SubStep::Load if loads == MAX_LOADS => {
                    // This `sub` is the loader now: the ones waiting on it go on.
                    self.hub.loaded(&topic, None);
                    return Some(Err(RpcError::new(
                        codes::INTERNAL,
                        "the snapshot could not be loaded",
                    )));
                }
                SubStep::Load => {
                    loads += 1;
                    if let Err(e) = self.load(&topic).await {
                        return Some(Err(e));
                    }
                }
            }
        }
    }

    /// Loads `topic`'s snapshot after [`Prepared::Load`] and hands it to the hub. The hub hears
    /// of the end even when this future is dropped half-way, so the `sub`s waiting on it go on.
    async fn load(&self, topic: &Topic) -> Result<(), RpcError> {
        struct Unfinished<'a> {
            hub: &'a Hub,
            topic: &'a Topic,
            finished: bool,
        }
        impl Drop for Unfinished<'_> {
            fn drop(&mut self) {
                if !self.finished {
                    self.hub.loaded(self.topic, None);
                }
            }
        }
        let mut guard = Unfinished {
            hub: &self.hub,
            topic,
            finished: false,
        };
        let loaded = self.snapshot(topic).await;
        let snapshot = loaded.as_ref().ok().cloned();
        guard.finished = true;
        match topic {
            // The answers still streaming are in memory only: laid over the store's
            // snapshot while the engine holds off their patches.
            Topic::Conversation(id) => self.engine.with_streaming(id, |streaming| {
                self.hub.loaded_with(topic, snapshot, streaming)
            }),
            _ => self.hub.loaded(topic, snapshot),
        }
        loaded.map(|_| ())
    }

    async fn snapshot(&self, topic: &Topic) -> Result<Value, RpcError> {
        match topic {
            Topic::Workspaces => to_json(self.engine.workspaces_snapshot().await?),
            Topic::Conversations => to_json(self.engine.conversations_snapshot().await?),
            Topic::Workspace(slug) => to_json(self.engine.workspace_snapshot(slug).await?),
            Topic::Conversation(id) => to_json(self.engine.conversation_snapshot(id).await?),
            Topic::Plugins(slug) => to_json(self.plugins_snapshot(slug).await?),
            Topic::Activity(slug) => to_json(self.activity_snapshot(slug).await?),
            Topic::Agents(slug) => to_json(self.engine.agents_snapshot(slug).await?),
            Topic::Secrets => to_json(self.secrets.snapshot().await),
            Topic::McpLinks => to_json(self.links.admin.list().await?),
            Topic::Accounts => to_json(self.accounts.snapshot().await?),
            Topic::Background => to_json(self.background.snapshot()),
        }
    }
}

fn parse_topic(text: &str) -> Result<Topic, RpcError> {
    Topic::parse(text).map_err(|e| RpcError::new(codes::INVALID_PARAMS, e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_secret_store_is_the_refusal_the_mcp_methods_answer() {
        let from_engine = RpcError::from(EngineError::SecretStoreLocked);
        let from_store = RpcError::from(papote_core::secret_store::SecretStoreError::Locked);
        assert_eq!(from_engine.code, codes::CONFLICT);
        assert_eq!(from_engine.data, from_store.data);
        assert_eq!(from_engine.message, from_store.message);
        assert_eq!(
            from_engine.data,
            Some(serde_json::json!({ "reason": "locked" }))
        );
    }
}
