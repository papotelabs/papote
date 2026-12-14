use super::*;
use crate::requests::{PlainRequests, plain_requests};
use crate::{Catalog, Host};
use async_trait::async_trait;
use papote_core::fakes::RecordingSink;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use serde_json::json;
use std::sync::Mutex;

/// The core's answerer: records what it is asked, for whom.
#[derive(Default)]
struct Recorded(Mutex<Vec<(String, String, String, Value)>>);

impl Recorded {
    fn asked(&self) -> Vec<(String, String, String, Value)> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

#[async_trait]
impl PluginAutomations for Recorded {
    async fn request(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        method: &str,
        params: Value,
    ) -> Result<Value, AutomationError> {
        let asked = (
            ws.to_string(),
            plugin.to_string(),
            method.to_owned(),
            params.clone(),
        );
        self.0.lock().unwrap_or_else(|p| p.into_inner()).push(asked);
        match method {
            AUTOMATION_SYNC if !params["automations"].is_array() => Err(AutomationError::Invalid(
                "automation.sync: missing field".into(),
            )),
            AUTOMATION_SYNC => Ok(json!({ "states": [{ "key": "p1" }], "refused": [{}, {}] })),
            AUTOMATION_STOP => Ok(json!({ "stopped": false })),
            _ => Ok(json!({ "states": [] })),
        }
    }
}

struct Setup {
    host: Host,
    core: Arc<Recorded>,
    sink: Arc<RecordingSink>,
    grant: PluginGrant,
    requests: PlainRequests,
    _dir: tempfile::TempDir,
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"))
}

/// A plugin `notes` found and added to `dev`, its grant holding `automation` or not, and the
/// requests of its runner.
fn setup(granted: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let folder = dir.path().join("plugins").join("notes");
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    let manifest = json!({
        "id": "notes", "name": "Notes", "category": "Tools", "version": "1.0.0", "api": 1,
        "permissions": { "host": ["automation"] }
    });
    std::fs::write(folder.join("plugin.json"), manifest.to_string())
        .unwrap_or_else(|e| panic!("{e}"));
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
    let core = Arc::new(Recorded::default());
    host.set_automations(core.clone());
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    grant.permissions.host = Vec::new();
    if granted {
        grant.permissions.host.push(HostCapability::Automation);
    }
    host.set_added(&ws(), vec![grant.clone()]);
    let plugin = PluginId::parse("notes").unwrap_or_else(|e| panic!("{e}"));
    // Anything outside the family goes on to the runner's other requests.
    let rest: Requests = Arc::new(|method, _| {
        crate::requests::plain(async move { Ok(json!({ "elsewhere": method })) })
    });
    let access = host.inner.automation_access(&ws(), &plugin);
    Setup {
        requests: plain_requests(with_automations(rest, access)),
        host,
        core,
        sink,
        grant,
        _dir: dir,
    }
}

fn relayed(params: Value) -> Value {
    json!({ "serving": null, "params": params })
}

#[tokio::test]
async fn the_grant_is_read_at_each_request_so_a_revoked_one_refuses_the_next() {
    let s = setup(true);
    let sync = relayed(json!({ "automations": [] }));
    let answered = (s.requests)(AUTOMATION_SYNC.into(), sync.clone()).await;
    assert!(answered.is_ok(), "{answered:?}");
    // The plugin and workspace are the host's to say; the params are the plugin's own.
    assert_eq!(
        s.core.asked(),
        [(
            "dev".into(),
            "notes".into(),
            AUTOMATION_SYNC.into(),
            json!({ "automations": [] })
        )]
    );
    // The person takes `automation` back while the runner runs.
    let mut without = s.grant.clone();
    without.permissions.host.clear();
    s.host.set_added(&ws(), vec![without]);
    for method in [AUTOMATION_SYNC, AUTOMATION_STATE, AUTOMATION_STOP] {
        let refused = (s.requests)(method.into(), sync.clone()).await;
        assert!(
            matches!(&refused, Err((REFUSED, m)) if m.contains("not granted automations")),
            "{method}: {refused:?}"
        );
    }
    assert_eq!(
        s.core.asked().len(),
        1,
        "a refused request never reaches the core"
    );
    // Granted again: answered again.
    s.host.set_added(&ws(), vec![s.grant.clone()]);
    let again = (s.requests)(AUTOMATION_STATE.into(), relayed(json!({}))).await;
    assert_eq!(again, Ok(json!({ "states": [] })));
    // Each one is in Activity, answered or refused.
    let logged = s.sink.activities();
    assert_eq!(logged.len(), 5);
    assert!(
        logged
            .iter()
            .all(|a| a.interface == ActivityInterface::Automation)
    );
    assert_eq!(logged[0].target, AUTOMATION_SYNC);
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[0].reason.as_deref(), Some("1 listed, 2 refused"));
    assert_eq!(logged[1].outcome, ActivityOutcome::Refused);
    assert_eq!(logged[1].reason.as_deref(), Some("not granted"));
    assert_eq!(logged[4].outcome, ActivityOutcome::Allowed);
}

#[tokio::test]
async fn a_plugin_never_granted_is_refused_whatever_it_asks() {
    let s = setup(false);
    let refused = (s.requests)(AUTOMATION_STATE.into(), relayed(json!({}))).await;
    assert!(matches!(refused, Err((REFUSED, _))), "{refused:?}");
    assert!(s.core.asked().is_empty());
}

#[tokio::test]
async fn a_plugin_cannot_approve_run_or_revoke() {
    for granted in [true, false] {
        let s = setup(granted);
        for method in [
            "automation.approve",
            "automation.runNow",
            "automation.revoke",
            "automation.finished",
            "automation.changed",
            "automation.",
        ] {
            let params = json!({ "workspace": "dev", "plugin": "notes", "key": "p1", "hash": "h" });
            for params in [params.clone(), relayed(params)] {
                let answer = (s.requests)(method.into(), params).await;
                assert!(
                    matches!(answer, Err((NO_METHOD, _))),
                    "{method}: {answer:?}"
                );
            }
        }
        assert!(s.core.asked().is_empty(), "the core is never asked");
        let logged = s.sink.activities();
        assert_eq!(logged.len(), 12);
        assert!(logged.iter().all(|a| a.outcome == ActivityOutcome::Refused));
    }
}

#[tokio::test]
async fn bad_params_are_invalid_and_other_requests_go_elsewhere() {
    let s = setup(true);
    // Not what a runner relays.
    let bare = (s.requests)(AUTOMATION_SYNC.into(), json!({ "automations": [] })).await;
    assert!(matches!(bare, Err((INVALID_PARAMS, _))), "{bare:?}");
    assert!(s.core.asked().is_empty());
    // The core's own refusal of the params keeps its code.
    let bad = (s.requests)(AUTOMATION_SYNC.into(), relayed(json!({}))).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    let stop = (s.requests)(AUTOMATION_STOP.into(), relayed(json!({ "key": "p1" }))).await;
    assert_eq!(stop, Ok(json!({ "stopped": false })));
    let logged = s.sink.activities();
    assert_eq!(logged[2].reason.as_deref(), Some("p1: nothing was running"));
    // Another family is not this one's to answer.
    let other = (s.requests)("settings.get".into(), json!({})).await;
    assert_eq!(other, Ok(json!({ "elsewhere": "settings.get" })));
    assert_eq!(s.sink.activities().len(), 3);
}

#[tokio::test]
async fn an_unbound_host_runs_no_automations() {
    let s = setup(true);
    s.host.set_automations(Arc::new(NoAutomations));
    let answer = (s.requests)(AUTOMATION_STATE.into(), relayed(json!({}))).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("runs no automations")),
        "{answer:?}"
    );
    assert_eq!(s.sink.activities()[0].outcome, ActivityOutcome::Failed);
}
