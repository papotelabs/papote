//! The Terminal plugin's handlers, called as the shell calls them for the Terminal tab
//! (`plugin.call` from the view `shell.tab:terminal`, which acts for the person), through the real
//! plugin host and runner, on the core's real terminals: a real shell is started and closed.
//! Then the agents' tools (step 20a), called as a conversation's turn calls them.

// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_core::fakes::{CountingIds, RecordingSink};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::terminal::CreateDesk;
use papote_core::plugin::view_ref::ViewRef;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, TerminalLink, Terminals, Timeouts};
use papote_terminal::profiles::{Detected, Profile, ProfileId, ProfileSource};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const PLUGIN: &str = "terminal";

/// The plugin's folder: this crate's parent.
fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// The runner: `PAPOTE_PLUGIN_RUNNER`, else the one beside this test in the target folder.
fn runner() -> PathBuf {
    if let Some(path) = std::env::var_os("PAPOTE_PLUGIN_RUNNER") {
        return path.into();
    }
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let test_exe = std::env::current_exe().unwrap();
    test_exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("papote-plugin-runner{exe}"))
}

/// The one shell of the test machine: cmd on Windows, sh elsewhere.
fn shell() -> Profile {
    let program = if cfg!(windows) {
        std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into())
    } else {
        "/bin/sh".into()
    };
    Profile {
        id: ProfileId::new("shell"),
        name: "Shell".into(),
        icon: "terminal".into(),
        argv: vec![program],
        env: BTreeMap::new(),
        source: ProfileSource::Detected,
    }
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn sha256_hex(path: &Path) -> String {
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A host whose one plugin is the built Terminal plugin, added to `dev` (with a folder) with its
/// grant as asked. Answers the host and the plugin's data folder.
fn host(lab: &Path) -> (Host, PathBuf) {
    host_with_desk(lab, Arc::new(CreateDesk::default()))
}

/// [`host`], its terminals sharing `creates`, the desk the engine opens a ticket on around each
/// agent's tool call (the approval gate of an agent's `create`).
fn host_with_desk(lab: &Path, creates: Arc<CreateDesk>) -> (Host, PathBuf) {
    let folder = lab.join("plugins/terminal");
    std::fs::create_dir_all(folder.join("dist/backend")).unwrap();
    std::fs::create_dir_all(folder.join("dist/views")).unwrap();
    std::fs::copy(
        plugin_dir().join("dist/views/tab.js"),
        folder.join("dist/views/tab.js"),
    )
    .unwrap();
    std::fs::copy(plugin_dir().join("plugin.json"), folder.join("plugin.json")).unwrap();
    let component = folder.join("dist/backend/terminal.wasm");
    std::fs::copy(plugin_dir().join("dist/backend/terminal.wasm"), &component).unwrap();
    let (catalog, warnings) = Catalog::load(&[lab.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let terminals = Terminals::with_profiles(
        Arc::new(CountingIds::default()),
        Detected {
            profiles: vec![shell()],
            login_shell: None,
        },
    );
    let sandbox = Sandbox {
        runner: runner(),
        app_data: lab.join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        browser: Default::default(),
        terminal: TerminalLink::new(Arc::new(terminals)).with_creates(creates),
    };
    let data = sandbox.data_dir(&ws(), PLUGIN);
    let timeouts = Timeouts {
        start: Duration::from_secs(120),
        ..Timeouts::default()
    };
    let host = Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        timeouts,
        Some(sandbox),
    );
    let workspace = lab.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    host.set_workspace_folder(&ws(), Some(workspace));
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| {
            let mut grant = PluginGrant::of(m, Timestamp(0));
            grant.component_sha256 = Some(sha256_hex(&component));
            grant
        })
        .collect();
    let found = host.found();
    assert_eq!(found.valid.len(), 1, "refused: {:?}", found.refused);
    host.set_added(&ws(), grants);
    (host, data)
}

/// Handler `handler` called by the Terminal tab.
async fn tab(host: &Host, handler: &str, args: Value) -> Value {
    let view = ViewRef::parse("shell.tab:terminal").unwrap();
    match host
        .call_view(&ws(), PLUGIN, Some(&view), handler, args)
        .await
    {
        Ok(value) => value,
        Err(e) => panic!("{handler}: {e}"),
    }
}

async fn status(host: &Host) -> String {
    host.refresh_status(&ws(), PLUGIN, "sessions")
        .await
        .unwrap()
        .text
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tab_opens_lists_and_closes_a_real_shell() {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let (host, data) = host(lab.path());

    let profiles = tab(&host, "list_profiles", json!({})).await;
    assert_eq!(profiles["profiles"][0]["id"], "shell", "{profiles}");
    assert_eq!(profiles["profiles"][0]["default"], true, "{profiles}");
    assert_eq!(
        status(&host).await,
        "No terminal running",
        "the core pushes the count right after the plugin starts"
    );

    let made = tab(&host, "create", json!({ "name": "e2e" })).await;
    let session = made["session"].as_str().unwrap().to_owned();
    assert_eq!(made["link"], format!("terminal:{session}"));
    assert_eq!(made["profile"], "shell");

    let listed = tab(&host, "list_sessions", json!({})).await;
    let row = &listed["sessions"][0];
    assert_eq!(
        (
            row["session"].as_str(),
            row["owner"].clone(),
            row["state"].clone()
        ),
        (
            Some(session.as_str()),
            json!({ "kind": "person" }),
            json!("running")
        ),
        "{listed}"
    );
    assert_eq!(status(&host).await, "1 terminal running");

    let layout = tab(&host, "layout", json!({})).await;
    assert_eq!(layout["tabs"][0]["session"], session.as_str(), "{layout}");
    assert_eq!(layout["tabs"][0]["name"], "e2e");
    let saved = std::fs::read_to_string(data.join("layout.json")).unwrap();
    assert!(
        saved.contains(&session),
        "the layout is kept in the plugin's data folder: {saved}"
    );

    // The person's own requests work from the tab.
    assert_eq!(
        tab(
            &host,
            "share",
            json!({ "session": session, "share": "read" })
        )
        .await,
        json!({ "share": "read" })
    );
    assert_eq!(
        tab(&host, "hold", json!({ "session": session })).await["held"],
        true
    );
    assert_eq!(
        tab(&host, "release", json!({ "session": session })).await["held"],
        false
    );

    // Without a view, Papote does not act for the person.
    let refused = host
        .call_view(&ws(), PLUGIN, None, "create", json!({}))
        .await;
    assert!(refused.is_err(), "{refused:?}");
    // An unknown param is refused by the plugin before the core.
    let view = ViewRef::parse("shell.tab:terminal").unwrap();
    let refused = host
        .call_view(
            &ws(),
            PLUGIN,
            Some(&view),
            "create",
            json!({ "owner": "person" }),
        )
        .await;
    assert!(refused.is_err(), "{refused:?}");

    let closed = tab(&host, "close", json!({ "session": session, "force": true })).await;
    assert_eq!(closed["ended"], true, "{closed}");
    assert_eq!(tab(&host, "layout", json!({})).await, json!({ "tabs": [] }));
    assert_eq!(status(&host).await, "No terminal running");
    assert_eq!(
        tab(&host, "list_sessions", json!({})).await,
        json!({ "sessions": [] })
    );
}

/// Agent tool `name` called by a turn of `conversation`, no working folder given: the result's
/// text read as JSON when it is, and whether it is an error.
async fn agent(
    host: &Host,
    conversation: &ConversationId,
    name: &str,
    args: Value,
) -> (Value, bool) {
    let plugin = PluginId::parse(PLUGIN).unwrap();
    let outcome = host
        .call_tool_for(conversation, None, &ws(), &plugin, name, &args)
        .await
        .unwrap();
    let body = serde_json::from_str(&outcome.content).unwrap_or(Value::String(outcome.content));
    (body, outcome.is_error)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_lists_opens_and_closes_its_own_shell() {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let desk = Arc::new(CreateDesk::default());
    let (host, data) = host_with_desk(lab.path(), desk.clone());
    std::fs::create_dir_all(lab.path().join("workspace/web")).unwrap();
    let a = ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8GA").unwrap();
    let b = ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8GB").unwrap();
    let plugin = PluginId::parse(PLUGIN).unwrap();

    // The person's custom profile is saved, and the agent never sees it.
    tab(
        &host,
        "save_profile",
        json!({ "profile": { "name": "box", "program": "cmd" } }),
    )
    .await;
    let (profiles, error) = agent(&host, &a, "list_profiles", json!({})).await;
    assert!(!error, "{profiles}");
    let ids: Vec<&str> = profiles["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["shell"], "{profiles}");
    let (refused, error) = agent(
        &host,
        &a,
        "create_session",
        json!({ "profile": "custom:box" }),
    )
    .await;
    assert!(
        error
            && refused
                .as_str()
                .unwrap()
                .contains("only the person starts those"),
        "{refused}"
    );

    // Outside a ticket of the engine, nobody can be asked: the core refuses, with its message.
    let (refused, error) = agent(&host, &a, "create_session", json!({})).await;
    assert!(
        error
            && refused
                .as_str()
                .unwrap()
                .contains("only during its tool call"),
        "{refused}"
    );
    // An approval mode that asks holds the creation.
    let (refused, error) = {
        let _ticket = desk.begin(&a, &plugin, true);
        agent(&host, &a, "create_session", json!({})).await
    };
    assert!(
        error
            && refused
                .as_str()
                .unwrap()
                .contains("until the person allows"),
        "{refused}"
    );

    // One that does not ask lets it go; a folder outside the workspace is refused.
    let (made, outside) = {
        let _ticket = desk.begin(&a, &plugin, false);
        let outside = agent(
            &host,
            &a,
            "create_session",
            json!({ "cwd": lab.path().to_str().unwrap() }),
        )
        .await;
        (
            agent(
                &host,
                &a,
                "create_session",
                json!({ "cwd": "web", "name": "agent e2e" }),
            )
            .await,
            outside,
        )
    };
    assert!(
        outside.1
            && outside
                .0
                .as_str()
                .unwrap()
                .contains("outside the workspace"),
        "{outside:?}"
    );
    assert!(!made.1, "{made:?}");
    let session = made.0["session"].as_str().unwrap().to_owned();
    assert_eq!(made.0["link"], format!("terminal:{session}"));
    assert!(made.0["cwd"].as_str().unwrap().ends_with("web"), "{made:?}");

    // Its conversation owns it; another sees it (all) without access, and may not close it.
    let (mine, _) = agent(&host, &a, "list_sessions", json!({})).await;
    assert_eq!(mine["sessions"][0]["access"], "owner", "{mine}");
    assert_eq!(mine["sessions"][0]["owner"]["kind"], "agent", "{mine}");
    assert_eq!(
        agent(&host, &b, "list_sessions", json!({})).await.0,
        json!({ "sessions": [] })
    );
    assert_eq!(
        agent(&host, &b, "list_sessions", json!({ "all": true }))
            .await
            .0["sessions"][0]["access"],
        "none"
    );
    let (refused, error) = agent(&host, &b, "close", json!({ "session": session })).await;
    assert!(error, "{refused}");

    // An agent's session has no tab of the person's layout.
    assert_eq!(tab(&host, "layout", json!({})).await, json!({ "tabs": [] }));
    let saved = std::fs::read_to_string(data.join("layout.json")).unwrap_or_default();
    assert!(!saved.contains(&session), "{saved}");

    let (closed, error) = agent(
        &host,
        &a,
        "close",
        json!({ "session": session, "force": true }),
    )
    .await;
    assert!(!error && closed["ended"] == true, "{closed}");
    assert_eq!(
        agent(&host, &a, "list_sessions", json!({ "all": true }))
            .await
            .0,
        json!({ "sessions": [] })
    );
}
