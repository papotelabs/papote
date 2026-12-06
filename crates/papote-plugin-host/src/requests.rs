//! Requests a plugin's process sends the core. These are answered:
//! - [`SETTINGS_GET`] `{}`, from any plugin (a native one directly, a wasm one through its
//!   runner's `papote:plugin/settings`): its resolved settings, the object `initialize` carried
//!   (wiki: Plugin manifest, Stored values);
//! - [`SECRET_READ`], from a wasm plugin's runner only: a declared secret's value, read from the
//!   core's secret source and logged (wiki: Plugin sandbox › `papote:secrets`: "it asks the
//!   core, one request per use, which the core answers from the secret store and logs").
//!
//! - [`SLOT_CALL`], from any plugin: the contributors of a slot it offers, called through the
//!   core (wiki: Plugin runtime, Calling the contributors of a slot; decision 26), answered by
//!   [`crate::slot_calls`];
//! - [`SLOT_LIST`], from any plugin: the contributions to a view slot it offers (wiki:
//!   Dashboard plugin, How the dashboard learns the list), answered by [`crate::slot_lists`];
//! - [`CLAUDE_STATUS`], from a wasm plugin's runner only, ungated: the Claude Code provider's
//!   detection and the plan's latest usage report (wiki: Claude plugin › The core request),
//!   read from [`crate::Sandbox::claude`];
//! - the `terminal.*` family ([`TERMINAL_PREFIX`]), from a wasm plugin's runner only: the
//!   core's terminals (wiki: Terminal plugin, Decision 1), answered by
//!   [`crate::requests_terminal`] from [`crate::Sandbox::terminal`], for a plugin granted
//!   `permissions.host: ["terminal"]`, for the caller its runner serves;
//! - the `browser.*` family ([`BROWSER_PREFIX`]), from a wasm plugin's runner only: the core's
//!   browser (wiki: Browser plugin, decision 11), answered by [`crate::requests_browser`] from
//!   [`crate::Sandbox::browser`], for a plugin granted `permissions.host: ["browser"]`, on the
//!   page of the caller its runner serves (piece 7, decision 14).
//!
//! Anything else is answered `-32601`.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::browser::BROWSER_PREFIX;
use papote_core::plugin::claude_status::{CLAUDE_STATUS, refresh_param};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::run::RUN_PREFIX;
use papote_core::plugin::secrets::{SECRET_READ, SecretReadError, SecretRefusal, check_declared};
use papote_core::plugin::settings::SETTINGS_GET;
use papote_core::plugin::slot_call::SLOT_CALL;
use papote_core::plugin::slot_list::SLOT_LIST;
use papote_core::plugin::terminal::TERMINAL_PREFIX;
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::host::Inner;
use crate::sandbox::{ClaudeSource, Secrets};

/// JSON-RPC: invalid params.
const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC: no such method.
const NO_METHOD: i64 = -32601;
/// The core refused or could not give what was asked (Papote's "not available").
const REFUSED: i64 = -32001;

/// An answer to a request: its result, or `(code, message)`.
pub(crate) type Answer = Result<Value, (i64, String)>;

/// Answers a process's requests to the core, by method and params.
pub(crate) type Requests =
    Arc<dyn Fn(String, Value) -> Pin<Box<dyn Future<Output = Answer> + Send>> + Send + Sync>;

/// The secret ids a runner is answered for, shared with the host so that a grant changed while
/// it runs (an **Always allow**, an **Allow once**) applies to its next `secret.read`.
pub(crate) type Declared = Arc<Mutex<Vec<String>>>;

/// How many of a runner's secret reads were answered "locked", over its slot's life. A tool
/// call that fails with more than when it began met the locked store, and its result says so
/// ([`papote_core::plugin::mcp::ToolOutcome::secret_store_locked`]). The runner serves one
/// message at a time, so a read counted during a call is that call's, but for a call queued
/// behind another of the same plugin.
pub(crate) type LockedReads = Arc<AtomicU64>;

/// A plugin's resolved settings now, as `settings.get` answers them; `None` once the host is
/// gone.
pub(crate) type SettingsNow = Arc<dyn Fn() -> Option<Value> + Send + Sync>;

/// Answers a process's `slot.call` or `slot.list` (the method) with its params; the caller is
/// fixed when it is made, so a plugin can only ever ask as itself.
pub(crate) type SlotCalls =
    Arc<dyn Fn(&str, Value) -> Pin<Box<dyn Future<Output = Answer> + Send>> + Send + Sync>;

/// Whether `method` is one of the slot requests a [`SlotCalls`] answers.
fn is_slot_request(method: &str) -> bool {
    method == SLOT_CALL || method == SLOT_LIST
}

/// The `slot.call`s and `slot.list`s of `plugin` in `ws`, answered by the host `inner`.
pub(crate) fn slot_calls(inner: Weak<Inner>, ws: WorkspaceSlug, plugin: String) -> SlotCalls {
    Arc::new(move |method, params| {
        let (inner, ws, plugin) = (inner.clone(), ws.clone(), plugin.clone());
        if method == SLOT_LIST {
            Box::pin(crate::slot_lists::slot_list(inner, ws, plugin, params))
        } else {
            Box::pin(crate::slot_calls::slot_call(inner, ws, plugin, params))
        }
    })
}

/// The settings of `plugin` in `ws` held by the host `inner`.
pub(crate) fn settings_now(inner: Weak<Inner>, ws: WorkspaceSlug, plugin: String) -> SettingsNow {
    Arc::new(move || inner.upgrade()?.settings_answer(&ws, &plugin))
}

fn answer_settings(settings: &SettingsNow) -> Answer {
    settings().ok_or_else(|| (REFUSED, "the core is stopping".into()))
}

/// The requests a native plugin may make: [`SETTINGS_GET`], [`SLOT_CALL`] and [`SLOT_LIST`].
pub(crate) fn native(settings: SettingsNow, slots: SlotCalls) -> Requests {
    Arc::new(move |method, params| {
        if is_slot_request(&method) {
            return slots(&method, params);
        }
        let answer = if method == SETTINGS_GET {
            answer_settings(&settings)
        } else {
            Err((NO_METHOD, format!("the core answers no {method:?}")))
        };
        Box::pin(async move { answer })
    })
}

/// What answers the requests of one runner: [`runner`]'s sources.
pub(crate) struct RunnerSources {
    /// Where its secrets are read.
    pub secrets: Secrets,
    /// Where `claude.status` is read.
    pub claude: ClaudeSource,
    /// Where `browser.*` is answered, its grant check and the callers it acts for.
    pub browser: crate::requests_browser::BrowserAccess,
    /// Where `terminal.*` is answered, its grant check and the callers it acts for.
    pub terminal: crate::requests_terminal::TerminalAccess,
    /// Where `run.*` is answered, its grant check and the callers it acts for.
    pub run: crate::requests_run::RunAccess,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
    /// Its declared secrets, from the recorded grant and what is lent, never the manifest.
    pub declared: Declared,
    /// Its secret reads answered "locked".
    pub locked: LockedReads,
    /// Its settings.
    pub settings: SettingsNow,
    /// Its `slot.call`s and `slot.list`s.
    pub slots: SlotCalls,
}

/// The requests a runner may make: its settings, its `slot.call`s and `slot.list`s,
/// `claude.status`, `browser.*`, and its `declared` secrets read from `secrets`, each read
/// answered "locked" counted in `locked`.
pub(crate) fn runner(sources: RunnerSources) -> Requests {
    let RunnerSources {
        secrets,
        claude,
        browser,
        terminal,
        run,
        ws,
        plugin,
        declared,
        locked,
        settings,
        slots,
    } = sources;
    Arc::new(move |method, params| {
        if is_slot_request(&method) {
            return slots(&method, params);
        }
        if method == CLAUDE_STATUS {
            return Box::pin(claude_status(claude.clone(), params));
        }
        if method.starts_with(BROWSER_PREFIX) {
            let (access, plugin) = (browser.clone(), plugin.clone());
            return Box::pin(crate::requests_browser::answer(
                access, plugin, method, params,
            ));
        }
        if method.starts_with(TERMINAL_PREFIX) {
            let access = terminal.clone();
            return Box::pin(crate::requests_terminal::answer(access, method, params));
        }
        if method.starts_with(RUN_PREFIX) {
            let access = run.clone();
            return Box::pin(crate::requests_run::answer(access, method, params));
        }
        let now = declared.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let (secrets, ws, plugin, declared) = (secrets.clone(), ws.clone(), plugin.clone(), now);
        let locked = locked.clone();
        let settings = (method == SETTINGS_GET).then(|| answer_settings(&settings));
        Box::pin(async move {
            if let Some(answer) = settings {
                return answer;
            }
            if method != SECRET_READ {
                return Err((NO_METHOD, format!("the core answers no {method:?}")));
            }
            let Some(id) = params.get("id").and_then(Value::as_str) else {
                return Err((INVALID_PARAMS, "secret.read needs an id".into()));
            };
            read(&secrets, &ws, &plugin, &declared, id, &locked).await
        })
    })
}

/// `claude.status`: no gate, as `settings.get` has none; the answer holds no credential.
async fn claude_status(claude: ClaudeSource, params: Value) -> Answer {
    let refresh = refresh_param(&params).map_err(|e| (INVALID_PARAMS, e))?;
    let status = claude.0.status(refresh).await.map_err(|e| (REFUSED, e.0))?;
    serde_json::to_value(status).map_err(|e| (REFUSED, e.to_string()))
}

async fn read(
    secrets: &Secrets,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    declared: &[String],
    id: &str,
    locked: &AtomicU64,
) -> Answer {
    let refused = |e: SecretRefusal| {
        eprintln!("papote-server: plugin {plugin} in {ws}: secret {id:?} refused: {e}");
        Err((REFUSED, e.to_string()))
    };
    if let Err(e) = check_declared(id, declared) {
        return refused(e);
    }
    match secrets.0.read(ws, plugin, id).await {
        Ok(Some(value)) => {
            // Every read is logged; never the value.
            eprintln!("papote-server: plugin {plugin} in {ws} read its secret {id:?}");
            Ok(json!({ "value": value }))
        }
        Ok(None) => refused(SecretRefusal::NotSet(id.to_owned())),
        // Locked is not "not set": the plugin and the person are told to unlock.
        Err(SecretReadError::Locked) => {
            locked.fetch_add(1, Ordering::SeqCst);
            refused(SecretRefusal::Locked(id.to_owned()))
        }
        Err(SecretReadError::Unavailable(why)) => refused(SecretRefusal::Unavailable {
            id: id.to_owned(),
            why,
        }),
    }
}

#[cfg(test)]
#[path = "requests_claude_tests.rs"]
mod claude_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use papote_core::plugin::secrets::SecretSource;

    struct OneSecret;

    #[async_trait]
    impl SecretSource for OneSecret {
        async fn read(
            &self,
            _workspace: &WorkspaceSlug,
            plugin: &PluginId,
            id: &str,
        ) -> Result<Option<String>, SecretReadError> {
            if id == "locked" {
                return Err(SecretReadError::Locked);
            }
            Ok((plugin.as_str() == "github" && id == "token").then(|| "s3cret".to_owned()))
        }
    }

    #[tokio::test]
    async fn a_runner_reads_only_its_declared_secrets_that_have_a_value() -> Result<(), String> {
        let declared: Declared = Arc::new(Mutex::new(vec!["unset".into()]));
        let locked = LockedReads::default();
        let requests = runner(RunnerSources {
            secrets: Secrets(Arc::new(OneSecret)),
            claude: ClaudeSource::default(),
            browser: Default::default(),
            terminal: crate::requests_terminal::TerminalAccess::refusing(
                WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
                PluginId::parse("github")?,
            ),
            run: crate::requests_run::RunAccess::refusing(
                WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
                PluginId::parse("github")?,
            ),
            ws: WorkspaceSlug::parse("main").map_err(|e| e.to_string())?,
            plugin: PluginId::parse("github")?,
            declared: declared.clone(),
            locked: locked.clone(),
            settings: Arc::new(|| Some(json!({ "maxReadKB": 256 }))),
            slots: Arc::new(|method, params| {
                let method = method.to_owned();
                Box::pin(async move { Ok(json!({ "asked": params, "method": method })) })
            }),
        });
        // A slot call and a slot list go to the host's answerer, params as sent.
        assert_eq!(
            requests(SLOT_CALL.into(), json!({ "slot": "github.x" })).await,
            Ok(json!({ "asked": { "slot": "github.x" }, "method": "slot.call" }))
        );
        assert_eq!(
            requests(SLOT_LIST.into(), json!({ "slot": "github.x" })).await,
            Ok(json!({ "asked": { "slot": "github.x" }, "method": "slot.list" }))
        );
        assert_eq!(
            requests(SETTINGS_GET.into(), json!({})).await,
            Ok(json!({ "maxReadKB": 256 }))
        );
        let refused = requests(SECRET_READ.into(), json!({ "id": "token" })).await;
        assert!(matches!(&refused, Err((REFUSED, m)) if m.contains("not declared")));
        // Allowed while it runs: the next read is answered.
        declared
            .lock()
            .map_err(|e| e.to_string())?
            .push("token".into());
        let ask = |method: &str, id: &str| requests(method.into(), json!({ "id": id }));
        assert_eq!(
            ask(SECRET_READ, "token").await,
            Ok(json!({ "value": "s3cret" }))
        );
        let undeclared = ask(SECRET_READ, "other").await;
        assert!(matches!(&undeclared, Err((REFUSED, m)) if m.contains("not declared")));
        let unset = ask(SECRET_READ, "unset").await;
        assert!(matches!(&unset, Err((REFUSED, m)) if m.contains("no value")));
        // A locked store says so, not "no value".
        declared
            .lock()
            .map_err(|e| e.to_string())?
            .push("locked".into());
        let answer = ask(SECRET_READ, "locked").await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("locked") && !m.contains("no value"))
        );
        // Counted, so a tool call that fails after it is marked; the other refusals are not.
        assert_eq!(locked.load(Ordering::SeqCst), 1);
        assert!(matches!(ask("files.read", "x").await, Err((NO_METHOD, _))));
        let bad = requests(SECRET_READ.into(), json!({})).await;
        assert!(matches!(bad, Err((INVALID_PARAMS, _))));
        Ok(())
    }
}
