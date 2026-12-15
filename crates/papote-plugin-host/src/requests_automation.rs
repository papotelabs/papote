//! The `automation.*` family as the host answers a runner (wiki: Automated notes › The host
//! capability and the server's methods), in this order:
//! 1. **The method.** Only [`AUTOMATION_SYNC`], [`AUTOMATION_STATE`] and [`AUTOMATION_STOP`]
//!    are a plugin's. Anything else of the family is `-32601`, whatever the grant:
//!    `automation.approve`, `automation.runNow` and `automation.revoke` are the person's
//!    press, sent by the shell to the server, and never reach the core from a plugin.
//! 2. **The grant.** A plugin whose grant in its workspace, read at each request, lacks
//!    `permissions.host: ["automation"]` is refused (`-32001`): a grant taken back while the
//!    runner runs refuses its next request.
//! 3. **The request.** The runner relays the plugin's params ([`RelayedRequest`]); which
//!    message it serves does not matter, since the list is the plugin's own (a timer's tick
//!    may sync). The core answers through its [`PluginAutomations`]
//!    ([`crate::Host::set_automations`]), for the plugin and workspace the host names, never
//!    ones the params name. Bad params are `-32602`; what could not be done `-32001`.
//!
//! Every request, answered or refused, is logged in Activity
//! (`interface: "automation"`, the method as target). A native backend has no way here.

use crate::host::Inner;
use crate::requests::{Answer, Requests};
use crate::requests_browser::Granted;
use crate::requests_secret::LogActivity;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use papote_core::automation::{
    AUTOMATION_PREFIX, AUTOMATION_STATE, AUTOMATION_STOP, AUTOMATION_SYNC, AutomationError,
    NoAutomations, PluginAutomations,
};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use serde_json::Value;
use std::sync::{Arc, Weak};

/// The core's answerer now: the one the server bound ([`crate::Host::set_automations`]).
pub(crate) type AutomationsNow = Arc<dyn Fn() -> Arc<dyn PluginAutomations> + Send + Sync>;

/// What answers one runner's `automation.*`: its plugin and workspace fixed when made, so it
/// can only ever list, read and stop its own automations.
#[derive(Clone)]
pub(crate) struct AutomationAccess {
    /// The core's answerer, read at each request.
    pub automations: AutomationsNow,
    /// The grant check, read at each request.
    pub granted: Granted,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
    /// Where each request is logged.
    pub log: LogActivity,
}

impl Inner {
    /// What answers the `automation.*` requests of a runner of `plugin` in `ws`, read from
    /// this host at each request: the recorded grant (widened by what is lent) and the
    /// answerer the server bound; Activity through the host's sink.
    pub(crate) fn automation_access(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
    ) -> AutomationAccess {
        let me: Weak<Inner> = self.me.clone();
        let sink = self.sink.clone();
        AutomationAccess {
            automations: Arc::new(move || match me.upgrade() {
                Some(inner) => inner.automations(),
                None => Arc::new(NoAutomations),
            }),
            granted: crate::requests_browser::holds(
                self.me.clone(),
                ws.clone(),
                plugin.clone(),
                HostCapability::Automation,
            ),
            ws: ws.clone(),
            plugin: plugin.clone(),
            log: Arc::new(move |activity| sink.plugin_activity(activity)),
        }
    }
}

/// `requests` that also answers a runner's `automation.*` family from `access`.
pub(crate) fn with_automations(requests: Requests, access: AutomationAccess) -> Requests {
    Arc::new(move |method, params| {
        if !method.starts_with(AUTOMATION_PREFIX) {
            return requests(method, params);
        }
        crate::requests::plain(answer(access.clone(), method, params))
    })
}

/// The methods a plugin's backend may send.
const PLUGIN_METHODS: [&str; 3] = [AUTOMATION_SYNC, AUTOMATION_STATE, AUTOMATION_STOP];

async fn answer(access: AutomationAccess, method: String, params: Value) -> Answer {
    let log = |outcome, reason: Option<String>| {
        (access.log)(Activity::one(
            access.ws.clone(),
            &access.plugin,
            ActivityInterface::Automation,
            method.clone(),
            outcome,
            0,
            reason,
        ));
    };
    if !PLUGIN_METHODS.contains(&method.as_str()) {
        let why = "no such request for a plugin".to_owned();
        log(ActivityOutcome::Refused, Some(why));
        return Err((NO_METHOD, format!("the core answers no {method:?}")));
    }
    if !(access.granted)() {
        log(ActivityOutcome::Refused, Some("not granted".to_owned()));
        let plugin = &access.plugin;
        return Err((
            REFUSED,
            format!(
                "{method}: plugin {plugin} is not granted automations (permissions.host: \
                 [\"automation\"])"
            ),
        ));
    }
    let relayed: RelayedRequest = match serde_json::from_value(params) {
        Ok(relayed) => relayed,
        Err(e) => {
            let why = format!("{method}: not a relayed request: {e}");
            log(ActivityOutcome::Refused, Some(why.clone()));
            return Err((INVALID_PARAMS, why));
        }
    };
    let key = relayed.params.get("key").and_then(Value::as_str);
    let key = key.map(str::to_owned);
    let port = (access.automations)();
    let (ws, plugin) = (&access.ws, &access.plugin);
    match port.request(ws, plugin, &method, relayed.params).await {
        Ok(answer) => {
            log(
                ActivityOutcome::Allowed,
                done(&method, key.as_deref(), &answer),
            );
            Ok(answer)
        }
        Err(e) => {
            let (code, outcome) = match &e {
                AutomationError::Invalid(_) => (INVALID_PARAMS, ActivityOutcome::Refused),
                AutomationError::NoMethod(_) => (NO_METHOD, ActivityOutcome::Refused),
                AutomationError::Unknown(_) | AutomationError::ChangedSinceShown => {
                    (REFUSED, ActivityOutcome::Refused)
                }
                AutomationError::Unavailable(_) | AutomationError::Store(_) => {
                    (REFUSED, ActivityOutcome::Failed)
                }
            };
            log(outcome, Some(e.to_string()));
            Err((code, e.to_string()))
        }
    }
}

/// What an answered request did, for Activity: how many automations a sync kept and refused,
/// whether a stop stopped a run. Never a prompt.
fn done(method: &str, key: Option<&str>, answer: &Value) -> Option<String> {
    let count = |field: &str| {
        answer
            .get(field)
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    };
    match method {
        AUTOMATION_SYNC => Some(format!(
            "{} listed, {} refused",
            count("states"),
            count("refused")
        )),
        AUTOMATION_STOP => {
            let stopped = answer.get("stopped").and_then(Value::as_bool) == Some(true);
            let what = if stopped {
                "stopped"
            } else {
                "nothing was running"
            };
            Some(format!("{}: {what}", key.unwrap_or_default()))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "requests_automation_tests.rs"]
mod tests;
