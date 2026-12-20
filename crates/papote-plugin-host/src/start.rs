//! What a plugin's process is, from its recorded grant in the workspace: a native backend runs
//! its own argv; a wasm one runs the runner, given the start configuration on its first stdin
//! line, once its component is compiled ([`crate::compile`]). And the start itself
//! ([`Inner::ensure_running`]): one at a time per slot, then `initialize` and `tools/list`
//! under the start timeout.
//!
//! The grant decides the kind (wiki: Plugin sandbox › the runner is started from the recorded
//! grant, never from the manifest on disk): a manifest whose kind is not the one recorded when
//! the plugin was added does not start ([`PluginGrant::allows`]), so an edited `plugin.json`
//! cannot turn a sandboxed plugin into a native one.

use crate::callers::Callers;
use crate::client::Client;
use crate::compile::{Outcome, component_of, sha256_file};
use crate::host::{Inner, Slot, SlotState, lock, running};
use crate::requests::Requests;
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::PluginError;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::manifest::{BackendKind, is_bare_program};
use papote_core::plugin::mcp::initialize_params;
use papote_core::plugin::permissions::HostOs;
use papote_core::plugin::program_env::proxy_variables;
use papote_core::plugin::sandbox::{ProxyAccess, network_entries};
use papote_core::plugin::view::{PluginState, paths};
use papote_core::process_owners::ProcessOwner;
use papote_core::provider::ToolSpec;
use papote_core::view::PatchOp;
use papote_process::Spec;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, watch};

/// How to start a slot's process.
pub(crate) struct Process {
    pub spec: Spec,
    /// For a wasm plugin, the start configuration, the runner's first stdin line.
    pub first: Option<String>,
    /// For a wasm plugin, its component, compiled before the spawn.
    pub component: Option<PathBuf>,
    /// The component hash its grant recorded when it was added.
    pub recorded_sha256: Option<String>,
    /// What answers the process's requests: its settings, slots and secrets (a native
    /// plugin's own `secret.read` included), and a runner's `claude.status` and `browser.*`.
    pub requests: Option<Requests>,
    /// Who each message to the process is for, read by `requests` ([`crate::callers`]).
    pub callers: Callers,
}

impl Inner {
    /// The process of `slot`, from its grant recorded in this workspace, run from `dir` (its
    /// dev copy, or its own folder without one). Refused when the manifest's backend kind is not
    /// the one the grant allows.
    pub(crate) fn process(&self, slot: &Slot, dir: &Path) -> Result<Process, String> {
        let backend = slot.manifest.backend.as_ref().ok_or("it has no backend")?;
        let callers = Callers::default();
        // The recorded grant, widened by what an **Allow once** lends while its turn runs.
        let grant: PluginGrant = self
            .widened_grant(&slot.ws, slot.manifest.id.as_str())
            .ok_or("it is not added to this workspace")?;
        grant.allows(backend.kind()).map_err(|e| e.to_string())?;
        if backend.kind() == BackendKind::Native {
            let mut spec = spec(slot, dir)?;
            // Advisory, as for a wasm plugin's programs: the process may connect directly. No
            // broker either way (wiki: Plugin sandbox › The native escape hatch).
            if let Some(proxy) = self.sandbox.as_ref().and_then(|s| s.proxy.as_ref()) {
                let network = network_entries(&grant).map_err(|e| format!("its grant: {e}"))?;
                // A new credential per start: the previous process's stops working.
                let access = proxy
                    .access(&slot.ws, &grant.plugin, network)
                    .map_err(|e| format!("cannot make the proxy credential: {e}"))?;
                spec = with_proxy(spec, &access);
            }
            return Ok(Process {
                spec,
                first: None,
                component: None,
                recorded_sha256: None,
                requests: Some(self.native_requests(slot, &callers)),
                callers,
            });
        }
        let sandbox = self
            .sandbox
            .as_ref()
            .ok_or("it is a wasm plugin and this Papote was started without the plugin runner")?;
        let folder = lock(&self.folders).get(&slot.ws).cloned();
        let line = sandbox.start_line(&slot.ws, folder, dir, &slot.manifest, &grant)?;
        // The secrets the runner may resolve are those of the grant it starts on.
        *lock(&slot.declared) = grant
            .permissions
            .secrets
            .iter()
            .map(|s| s.id.clone())
            .collect();
        Ok(Process {
            spec: environment(Spec::new(&sandbox.runner).cwd(dir), slot),
            first: Some(line),
            component: component_of(dir, &slot.manifest),
            requests: Some(self.runner_requests(slot, sandbox, &grant, &callers)),
            recorded_sha256: grant.component_sha256,
            callers,
        })
    }

    /// What answers a runner's requests for `slot`, started on `grant`: its secrets,
    /// `claude.status`, its own `provider.status`, `browser.*`, `terminal.*`, `run.*`, settings
    /// and slots, `automation.*`, then `grant.ask`. `callers` says who each message served is for.
    fn runner_requests(
        &self,
        slot: &Slot,
        sandbox: &crate::sandbox::Sandbox,
        grant: &PluginGrant,
        callers: &Callers,
    ) -> Requests {
        use crate::requests_browser as browser;
        let (me, ws, plugin) = (&self.me, &slot.ws, &grant.plugin);
        let base = crate::requests::runner(crate::requests::RunnerSources {
            secrets: sandbox.secrets.clone(),
            claude: sandbox.claude.clone(),
            providers: sandbox.providers.clone(),
            browser: browser::BrowserAccess {
                link: sandbox.browser.clone(),
                granted: browser::granted(me.clone(), ws.clone(), plugin.clone()),
                person_granted: browser::person_granted(me.clone(), ws.clone(), plugin.clone()),
                callers: callers.clone(),
                program: browser::program(me.clone(), ws.clone(), plugin.clone()),
                rules: browser::rules(me.clone(), ws.clone(), plugin.clone(), &sandbox.browser),
                ..Default::default()
            },
            terminal: self.terminal_access(ws, plugin, callers),
            run: self.run_access(ws, plugin, callers),
            conversation: self.conversation_access(ws, plugin, callers),
            ws: ws.clone(),
            plugin: plugin.clone(),
            declared: slot.declared.clone(),
            locked: slot.locked_reads.clone(),
            settings: self.settings_now(slot),
            slots: self.slot_calls(slot),
        });
        let confirm = self.confirm_access(ws, plugin, &slot.manifest.name, callers);
        let base = crate::requests_confirm::with_confirms(base, confirm, true);
        let automation = self.automation_access(ws, plugin);
        let base = crate::requests_automation::with_automations(base, automation);
        let accounts = self.account_access(ws, plugin, callers, None);
        let base = crate::requests_account::with_accounts(base, accounts);
        crate::requests_grant::with_grants(
            base,
            crate::requests_grant::GrantAccess {
                inner: me.clone(),
                callers: callers.clone(),
                ws: ws.clone(),
                plugin: plugin.clone(),
            },
        )
    }

    /// Withdraws the proxy credential of `slot`'s plugin in its workspace: its process (a
    /// native plugin, or a runner and the programs it started) stopped, failed to start or was
    /// removed. A start issues a new one.
    pub(crate) fn withdraw_credential(&self, slot: &Slot) {
        if let Some(proxy) = self.sandbox.as_ref().and_then(|s| s.proxy.as_ref()) {
            proxy.credentials().revoke(&slot.ws, &slot.manifest.id);
        }
    }

    /// The compile of `slot`'s component, the one under way or done for the file as it is now,
    /// else one started now; not waited for. `None` when there is nothing to compile: a native
    /// plugin, one not added here or whose grant does not allow its manifest's kind, or a host
    /// without the runner (the start says why). Only the component path and the grant's
    /// [`PluginGrant::allows`] are needed: the rest of the start configuration is the start's.
    pub(crate) async fn compile_of(
        self: &Arc<Self>,
        slot: &Slot,
    ) -> Option<watch::Receiver<Option<Outcome>>> {
        let component = component_of(&slot.dir, &slot.manifest)?;
        {
            let added = lock(&self.added);
            self.grant_in(&added, &slot.ws, slot.manifest.id.as_str())?
                .allows(BackendKind::Wasm)
                .ok()?;
        }
        self.compile_job(slot.manifest.id.as_str(), component)
            .await
            .ok()
    }

    /// Makes sure the component of `process` is compiled. `waited` is the outcome of the compile
    /// the start waited for before it took the start lock: a failure is the start's; otherwise
    /// the compile for the file as it is now is used (the same one, done, unless the file
    /// changed meanwhile). A component changed since the plugin was added is an update: it
    /// starts under the same grant, and the digest the runner compiled is logged.
    ///
    /// The compile is that of the plugin's own component; a dev copy run instead is the same
    /// bytes (the runner finds their compiled code by content), unless the plugin was rebuilt
    /// between the compile and the copy: then the copy is compiled, so the runner never compiles
    /// under the start timeout.
    pub(crate) async fn ready(
        self: &Arc<Self>,
        slot: &Slot,
        process: &Process,
        waited: Option<Outcome>,
    ) -> Result<(), String> {
        let Some(component) = &process.component else {
            return Ok(());
        };
        if let Some(Err(why)) = waited {
            return Err(why);
        }
        let id = slot.manifest.id.as_str();
        let own = component_of(&slot.dir, &slot.manifest).unwrap_or_else(|| component.clone());
        let mut digest = self.compiled(id, own.clone()).await?;
        if *component != own {
            let copy = component.clone();
            let copied = tokio::task::spawn_blocking(move || sha256_file(&copy))
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| format!("cannot read its component {}: {e}", component.display()))?;
            if copied != digest {
                digest = self.compiled(id, component.clone()).await?;
            }
        }
        if let Some(recorded) = &process.recorded_sha256
            && *recorded != digest
        {
            eprintln!(
                "papote-server: plugin {id} in {}: its component changed since it was added \
                 (sha256 {recorded} then, {digest} now); started under its recorded grant",
                slot.ws
            );
        }
        Ok(())
    }
}

impl Inner {
    /// The running process of `slot`, started if idle. A failed plugin stays failed until
    /// `plugin.restart`.
    pub async fn ensure_running(
        self: &Arc<Self>,
        slot: &Arc<Slot>,
    ) -> Result<Arc<Client>, PluginError> {
        if let Some(c) = running(slot) {
            return Ok(c);
        }
        refused(&lock(&slot.state))?;
        // A wasm component is compiled before the start lock is taken: a restart or a folder
        // change during a long compile is not held up by it. The process is computed again
        // under the lock, from the grant and folder as they are then.
        let waited = match self.compile_of(slot).await {
            Some(compile) => {
                self.mark_starting(slot);
                Some(crate::compile::finished(compile).await)
            }
            None => None,
        };
        let _starting = slot.start.lock().await;
        let generation = {
            let mut st = lock(&slot.state);
            if let Some(c) = &st.client {
                return Ok(c.clone());
            }
            refused(&st)?;
            crate::shutdown::refuse_when_closing(self)?;
            st.generation += 1;
            st.generation
        };
        self.set_phase(slot, PluginState::Starting, None);
        let _shown = self.starting(slot); // in the tray until the start ends, either way
        match self.launch(slot, generation, waited).await {
            Ok((client, tools)) => {
                let current = {
                    let mut st = lock(&slot.state);
                    let current = st.generation == generation;
                    if current {
                        st.client = Some(client.clone());
                        st.tools = Some(tools);
                        st.busy.started();
                    }
                    current
                };
                if !current {
                    // Removed from the workspace, or the server stopping, while it started.
                    client.kill();
                    self.withdraw_credential(slot);
                    crate::shutdown::refuse_when_closing(self)?;
                    return Err(PluginError::not_found(
                        NotFoundReason::NotAdded,
                        format!(
                            "plugin {} was removed from workspace {}",
                            slot.manifest.id, slot.ws
                        ),
                    ));
                }
                self.set_phase(slot, PluginState::Running, None);
                tokio::spawn(crate::lifecycle::watch_idle(
                    Arc::downgrade(self),
                    slot.clone(),
                    generation,
                ));
                self.forward_terminal_counts(slot, &client);
                tokio::spawn(crate::status::refresh_all(
                    self.clone(),
                    slot.clone(),
                    client.clone(),
                ));
                Ok(client)
            }
            Err(why) => {
                // The start lock is held: no other start has issued a credential since.
                self.withdraw_credential(slot);
                self.set_phase(slot, PluginState::Failed, Some(why.clone()));
                Err(PluginError::Unavailable(why))
            }
        }
    }

    /// Starts the slot's process in a task of its own, so a caller that stops waiting (a step
    /// that moves on, a turn that is stopped) never leaves a start half done.
    pub fn start_in_background(self: &Arc<Self>, slot: Arc<Slot>) -> tokio::task::JoinHandle<()> {
        let host = self.clone();
        tokio::spawn(async move {
            // A failure shows on the topic; nothing more to do here.
            let _ = host.ensure_running(&slot).await;
        })
    }

    /// Shows an idle plugin as starting while its start waits for the compile, outside the
    /// start lock; left as it is when another start got further meanwhile.
    fn mark_starting(&self, slot: &Slot) {
        {
            let mut st = lock(&slot.state);
            if !st.phase.startable() || st.client.is_some() {
                return;
            }
            st.phase = PluginState::Starting;
            st.error = None;
        }
        self.publish(
            slot,
            vec![
                PatchOp::set(paths::state(&slot.manifest.id), &PluginState::Starting),
                PatchOp::set(paths::error(&slot.manifest.id), &None::<String>),
            ],
        );
    }

    async fn launch(
        self: &Arc<Self>,
        slot: &Arc<Slot>,
        generation: u64,
        waited: Option<crate::compile::Outcome>,
    ) -> Result<(Arc<Client>, Vec<ToolSpec>), String> {
        // A local folder is never run in place: its files are copied first.
        let copy = self.dev_copy(slot).await?;
        let dir = copy
            .as_ref()
            .map_or_else(|| slot.dir.clone(), |c| c.dir().to_owned());
        // Built off the async threads: it looks at the runner's file, and the settings that
        // `initialize` gives are read now if not held yet.
        self.fill_settings(&slot.ws, std::slice::from_ref(&slot.manifest))
            .await;
        let (me, of) = (self.clone(), slot.clone());
        let process = tokio::task::spawn_blocking(move || me.process(&of, &dir))
            .await
            .map_err(|e| e.to_string())??;
        // A wasm component is compiled first; the start timeout counts from the spawn.
        self.ready(slot, &process, waited).await?;
        let (spec, first, requests, callers) = (
            process.spec,
            process.first,
            process.requests,
            process.callers,
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let id = &slot.manifest.id;
        let (plugin, workspace) = (id.clone(), Some(slot.ws.clone()));
        let owned = |pid| {
            self.register_process(
                pid,
                ProcessOwner::Plugin {
                    id: plugin,
                    workspace,
                },
            )
        };
        let client = Client::start(spec, first, id.to_string(), tx, requests, callers, owned)
            .map_err(|e| e.to_string())?;
        {
            let mut st = lock(&slot.state);
            if st.generation == generation {
                st.copy = copy.as_ref().map(Arc::downgrade);
            }
        }
        // The copy lives as long as the task that reads the process: until it is gone.
        tokio::spawn(crate::lifecycle::events(
            Arc::downgrade(self),
            slot.clone(),
            generation,
            rx,
            copy,
        ));
        // The step the start is on, for the time-out's message: the call's own time-out and the
        // start's end at about the same moment, and either may be seen first.
        let step = std::sync::Mutex::new("initialize");
        let started = async {
            let settings = self.settings_of(&slot.ws, &slot.manifest).settings.values;
            let mut params = initialize_params(&self.version, &settings);
            // Its workspace and own folders, beside the settings.
            crate::workspace_meta::extend(&mut params, self.initialize_meta(slot).await);
            client
                .call("initialize", params, self.timeouts.start)
                .await?;
            client.notify("notifications/initialized", json!({}));
            *step.lock().unwrap_or_else(|p| p.into_inner()) = "tools/list";
            let ask = |params| client.call("tools/list", params, self.timeouts.start);
            let listed = crate::tool_pages::list_tools(id, ask).await?;
            for fault in &listed.faults {
                eprintln!("papote-server: plugin {id}: {fault}");
            }
            Ok::<_, PluginError>(listed.tools)
        };
        match tokio::time::timeout(self.timeouts.start, started).await {
            Ok(Ok(tools)) => Ok((client, tools)),
            Ok(Err(e)) => Err(start_failure(&client, &e.to_string())),
            Err(_) => {
                let step = *step.lock().unwrap_or_else(|p| p.into_inner());
                Err(start_failure(
                    &client,
                    &format!("it did not answer {step} in time"),
                ))
            }
        }
    }
}

/// Why a slot in `st` may not start: failed until `plugin.restart`, or without a backend.
fn refused(st: &SlotState) -> Result<(), PluginError> {
    match st.phase {
        PluginState::Failed => Err(PluginError::Unavailable(
            st.error.clone().unwrap_or_default(),
        )),
        PluginState::NoBackend => Err(PluginError::Unavailable("it has no backend".into())),
        _ => Ok(()),
    }
}

fn start_failure(client: &Client, why: &str) -> String {
    client.kill();
    let stderr = client.stderr.last_lines(5);
    if stderr.is_empty() {
        format!("could not start: {why}")
    } else {
        format!("could not start: {why}; stderr ends with:\n{stderr}")
    }
}

/// The process of a native plugin: the backend's argv for this OS, in `dir` (its copy or its
/// folder), with an allow-listed environment ([`environment`]).
fn spec(slot: &Slot, dir: &Path) -> Result<Spec, String> {
    let backend = slot.manifest.backend.as_ref().ok_or("it has no backend")?;
    let (program, args) = backend
        .argv(std::env::consts::OS)
        .split_first()
        .ok_or("backend.run is empty")?;
    let program = if is_bare_program(program) {
        PathBuf::from(program)
    } else {
        dir.join(program)
    };
    Ok(environment(Spec::new(program).args(args).cwd(dir), slot))
}

/// `spec` with the proxy variables pointing at the core proxy with `access`, and `NO_PROXY`
/// removed (the allow-list already drops it; kept so no host is sent around the proxy by the
/// person's own setting should the list grow).
fn with_proxy(spec: Spec, access: &ProxyAccess) -> Spec {
    let mut spec = spec.env_remove("NO_PROXY").env_remove("no_proxy");
    for (key, value) in proxy_variables(HostOs::current(), access) {
        spec = spec.env(key, value);
    }
    spec
}

/// An empty environment plus the allow-list of [`crate::native_env`] and `PAPOTE_WORKSPACE`
/// and `PAPOTE_PLUGIN`: for a native plugin and for the runner alike (the runner gives its
/// component an environment of its own).
fn environment(spec: Spec, slot: &Slot) -> Spec {
    let mut spec = spec.env_clear();
    for (name, value) in crate::native_env::inherited(std::env::vars_os()) {
        spec = spec.env(name, value);
    }
    spec.env("PAPOTE_WORKSPACE", slot.ws.as_str())
        .env("PAPOTE_PLUGIN", slot.manifest.id.as_str())
}

#[cfg(test)]
#[path = "restart_tests.rs"]
mod restart_tests;
