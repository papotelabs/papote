//! The `papote:plugin/terminal` import through the real runner and the plugin host (wiki:
//! Terminal plugin, Decision 1): refused without the `host: terminal` grant; with it, a tool
//! call reaches the core's terminals, and the call of a view marked `actsForPerson` does when
//! the grant holds `terminal.person` (`browser.person` does not stand for it); a view not marked
//! so is refused, the runner naming the caller and never the plugin.

use crate::host_lab;

use host_lab::{Lab, built_runner, id, slow_timeouts, ws};
use papote_core::fakes::CountingIds;
use papote_core::ids::ConversationId;
use papote_core::plugin::view_ref::ViewRef;
use papote_core::plugin::{PluginError, PluginHost};
use papote_plugin_host::{Host, Sandbox, TerminalLink, Terminals};
use papote_terminal::profiles::{Detected, Profile, ProfileId, ProfileSource};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The one shell the fake machine has; never started by these tests.
fn shell() -> Profile {
    Profile {
        id: ProfileId::new("sh"),
        name: "Shell".into(),
        icon: "terminal".into(),
        argv: vec!["/bin/sh".into()],
        env: BTreeMap::new(),
        source: ProfileSource::Detected,
    }
}

/// A host whose plugin asks for `host`, granted as asked, over terminals with one profile. Its
/// `terminal` tab acts for the person when `host` asks for `terminal.person` or
/// `browser.person` (one of which the manifest reader requires of it), its `notes` tab does not;
/// so for the panels it lends to the Dashboard, `sessions` and `plain`.
fn host_asking(host: Value) -> (Lab, Host) {
    let acts = host.as_array().is_some_and(|h| {
        h.iter()
            .any(|c| c == "terminal.person" || c == "browser.person")
    });
    let tabs = json!({ "shell.tab": [
        { "id": "terminal", "title": "Terminal", "view": "dist/tab.js", "actsForPerson": acts },
        { "id": "notes", "title": "Notes", "view": "dist/notes.js" }
    ], "dashboard.panel": [
        { "id": "sessions", "view": "dist/sessions.js", "actsForPerson": acts },
        { "id": "plain", "view": "dist/plain.js" }
    ] });
    let lab = Lab::with_contributions(json!({ "host": host }), tabs);
    let detected = Detected {
        profiles: vec![shell()],
        login_shell: None,
    };
    let terminals = Terminals::with_profiles(Arc::new(CountingIds::default()), detected);
    let sandbox = Sandbox {
        runner: built_runner(),
        app_data: lab.app_data(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: TerminalLink::new(Arc::new(terminals)),
        run: Default::default(),
    };
    let (host, _) = lab.host_in(sandbox, slow_timeouts(), |_| {});
    (lab, host)
}

/// The plugin's `terminal` tool, called by a turn of a conversation: the core's answer, or
/// `{ "error": … }`.
async fn tool(host: &Host, method: &str, params: Value) -> Value {
    let conversation = ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8GA").unwrap();
    let args = json!({ "method": method, "params": params });
    let outcome = host
        .call_tool_for(&conversation, None, &ws(), &id(), "terminal", &args)
        .await
        .unwrap();
    if outcome.is_error {
        return json!({ "error": outcome.content });
    }
    serde_json::from_str(&outcome.content).unwrap()
}

/// The plugin's `terminal` handler, called by the view the shell names `view`.
async fn view(host: &Host, view: &str, method: &str) -> Result<Value, PluginError> {
    let view = ViewRef::parse(view).unwrap();
    let args = json!({ "method": method, "params": {} });
    host.call_view(&ws(), id().as_str(), Some(&view), "terminal", args)
        .await
}

/// The profile list the core answers for the fake machine.
fn profiles() -> Value {
    json!({
        "profiles": [
            { "id": "sh", "name": "Shell", "icon": "terminal", "source": "detected", "default": true }
        ],
        "chosenMissing": false
    })
}

#[tokio::test]
async fn a_plugin_without_the_grant_is_refused() {
    let (_lab, host) = host_asking(json!(["clipboard.write"]));
    let answer = tool(&host, "terminal.list_profiles", json!({})).await;
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("is not granted terminals"), "{answer}");
}

#[tokio::test]
async fn a_granted_plugins_tool_call_lists_the_profiles() {
    let (_lab, host) = host_asking(json!(["terminal"]));
    let answer = tool(&host, "terminal.list_profiles", json!({})).await;
    assert_eq!(answer, profiles());

    // The plugin cannot name whom it acts for, and the import carries no other family.
    let named = json!({ "owner": "person" });
    let answer = tool(&host, "terminal.list_sessions", named).await;
    assert!(answer["error"].as_str().is_some(), "{answer}");
    let answer = tool(&host, "browser.status", json!({})).await;
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("is not a terminal request"), "{answer}");
}

#[tokio::test]
async fn a_view_reaches_the_terminals_only_when_it_acts_for_the_person() {
    let (_lab, host) = host_asking(json!(["terminal", "terminal.person"]));
    let answer = view(&host, "shell.tab:terminal", "terminal.list_profiles")
        .await
        .unwrap();
    assert_eq!(answer, profiles());

    let answer = view(&host, "shell.tab:notes", "terminal.list_profiles")
        .await
        .unwrap();
    assert!(answer["error"].as_str().is_some(), "{answer}");
}

#[tokio::test]
async fn a_lent_panel_marked_acting_lists_the_sessions_as_the_person_does() {
    let (_lab, host) = host_asking(json!(["terminal", "terminal.person"]));
    let answer = view(&host, "dashboard.panel:sessions", "terminal.list_sessions")
        .await
        .unwrap();
    assert_eq!(answer, json!({ "sessions": [] }));

    let answer = view(&host, "dashboard.panel:plain", "terminal.list_sessions")
        .await
        .unwrap();
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("does not act for the person"), "{answer}");
}

#[tokio::test]
async fn browser_person_does_not_act_for_the_person_in_the_terminals() {
    let (_lab, host) = host_asking(json!(["terminal", "browser", "browser.person"]));
    // The tab is `actsForPerson`, allowed by `browser.person`, but the terminals ask their own;
    // so is the lent panel.
    for acting in ["shell.tab:terminal", "dashboard.panel:sessions"] {
        let answer = view(&host, acting, "terminal.list_profiles").await.unwrap();
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(error.contains("terminal.person"), "{acting}: {answer}");
    }
}
