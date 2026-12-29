//! `terminal.*` as a runner's requests reach the host: the grant, the caller taken from the
//! message, and list, create and close for the person and for agents, on real shells (`cmd` on
//! Windows, `sh` elsewhere) started in a temporary workspace folder.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::callers::Caller as Message;
use papote_core::fakes::CountingIds;
use papote_core::ids::ConversationId;
use papote_core::plugin::terminal::CreateDesk;
use papote_terminal::profiles::{Detected, Profile, ProfileSource};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

pub(super) const A: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GA";
pub(super) const B: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8GB";
/// Message ids: an agent of A, of B, the person, a view that does not act for the person.
pub(super) const AGENT_A: u64 = 1;
pub(super) const AGENT_B: u64 = 2;
pub(super) const PERSON: u64 = 3;
const VIEW: u64 = 4;

fn shell() -> Profile {
    let argv = if cfg!(windows) {
        let comspec = std::env::var("ComSpec").unwrap_or(r"C:\Windows\System32\cmd.exe".into());
        vec![comspec]
    } else {
        vec!["/bin/sh".to_owned()]
    };
    Profile {
        id: ProfileId::new("sh"),
        name: "Shell".into(),
        icon: "terminal".into(),
        argv,
        env: BTreeMap::new(),
        source: ProfileSource::Detected,
    }
}

pub(super) struct Rig {
    pub access: TerminalAccess,
    pub terminals: Arc<Terminals>,
    pub desk: Arc<CreateDesk>,
    pub settings: Arc<Mutex<Value>>,
    pub workspace: tempfile::TempDir,
    pub work: tempfile::TempDir,
    _entered: Vec<crate::callers::Entered<'static>>,
}

/// A granted plugin `terminal` in `main`, its workspace folder and A's working folder
/// temporary, with the four callers waiting for answers.
pub(super) fn rig(granted: bool) -> Rig {
    let detected = Detected {
        profiles: vec![shell()],
        login_shell: None,
    };
    let terminals = Arc::new(Terminals::with_profiles(
        Arc::new(CountingIds::default()),
        detected,
    ));
    let desk = Arc::new(CreateDesk::default());
    let workspace = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    // Leaked so the entries outlive the rig's borrow; a test's process is short.
    let callers: &'static Callers = Box::leak(Box::default());
    let entered = vec![
        callers.enter(
            AGENT_A,
            Message::Tool(conv(A), Some(work.path().to_path_buf())),
        ),
        callers.enter(AGENT_B, Message::Tool(conv(B), None)),
        callers.enter(PERSON, Message::Person),
        callers.enter(VIEW, Message::View(None)),
    ];
    let settings = Arc::new(Mutex::new(json!({})));
    let read = settings.clone();
    let folder = workspace.path().to_path_buf();
    let access = TerminalAccess {
        link: TerminalLink::new(terminals.clone()).with_creates(desk.clone()),
        granted: Arc::new(move || granted),
        person_granted: Arc::new(move || granted),
        callers: callers.clone(),
        settings: Arc::new(move || Some(read.lock().unwrap().clone())),
        folder: Arc::new(move || Some(folder.clone())),
        ws: WorkspaceSlug::parse("main").unwrap(),
        plugin: PluginId::parse("terminal").unwrap(),
    };
    Rig {
        access,
        terminals,
        desk,
        settings,
        workspace,
        work,
        _entered: entered,
    }
}

pub(super) fn conv(id: &str) -> ConversationId {
    ConversationId::parse(id).unwrap()
}

impl Rig {
    pub async fn ask(&self, from: u64, method: &str, params: Value) -> Answer {
        let relayed = json!({ "serving": from, "params": params });
        answer(self.access.clone(), method.into(), relayed).await
    }

    /// `terminal.create` by an agent of `conversation` (message `from`) during a tool call
    /// whose approval mode asks nothing.
    pub async fn agent_create(&self, from: u64, conversation: &str, params: Value) -> Answer {
        let plugin = self.access.plugin.clone();
        let _call = self.desk.begin(&conv(conversation), &plugin, false);
        self.ask(from, TERMINAL_CREATE, params).await
    }

    pub async fn sessions(&self, from: u64, all: bool) -> Vec<Value> {
        let list = self.ask(from, TERMINAL_LIST_SESSIONS, json!({ "all": all }));
        let list = list.await.unwrap();
        list["sessions"].as_array().unwrap().clone()
    }

    pub async fn close(&self, from: u64, session: &Value) -> Answer {
        let params = json!({ "session": session, "force": true });
        self.ask(from, TERMINAL_CLOSE, params).await
    }
}

pub(super) fn refused(answer: Answer, code: i64, words: &str) {
    match answer {
        Err((c, why)) => {
            assert_eq!(c, code, "{why}");
            assert!(why.contains(words), "{why:?} lacks {words:?}");
        }
        Ok(v) => panic!("answered {v}, expected a refusal with {words:?}"),
    }
}

#[tokio::test]
async fn a_plugin_without_the_grant_is_refused_whatever_it_asks() {
    let rig = rig(false);
    for method in [TERMINAL_LIST_PROFILES, TERMINAL_CREATE, "terminal.anything"] {
        refused(
            rig.ask(PERSON, method, json!({})).await,
            REFUSED,
            "not granted terminals",
        );
    }
    assert!(
        rig.terminals
            .existing(&rig.access.ws, &rig.access.plugin)
            .is_none()
    );
}

#[tokio::test]
async fn the_caller_is_the_messages_and_never_the_plugins() {
    let rig = rig(true);
    let none = answer(
        rig.access.clone(),
        TERMINAL_LIST_SESSIONS.into(),
        json!({ "serving": null, "params": {} }),
    );
    refused(none.await, REFUSED, "answered only while the plugin serves");
    refused(
        rig.ask(99, TERMINAL_LIST_SESSIONS, json!({})).await,
        REFUSED,
        "answered only",
    );
    refused(
        rig.ask(VIEW, TERMINAL_LIST_SESSIONS, json!({})).await,
        REFUSED,
        "names no view",
    );
    let owner = json!({ "owner": { "kind": "person" } });
    refused(
        rig.agent_create(AGENT_A, A, owner).await,
        INVALID_PARAMS,
        "unknown field `owner`",
    );
    refused(
        rig.ask(PERSON, TERMINAL_LIST_PROFILES, json!({ "v": 2 }))
            .await,
        INVALID_PARAMS,
        "version 2",
    );
    refused(
        rig.ask(PERSON, "terminal.unknown", json!({})).await,
        -32601,
        "terminal.unknown",
    );
}

#[tokio::test]
async fn the_person_is_answered_only_with_terminal_person_in_the_grant() {
    let mut rig = rig(true);
    rig.access.person_granted = Arc::new(|| false);
    for method in [TERMINAL_LIST_SESSIONS, TERMINAL_CREATE] {
        refused(
            rig.ask(PERSON, method, json!({})).await,
            REFUSED,
            "permissions.host: [\"terminal.person\"]",
        );
    }
    // An agent's call does not act for the person, so it needs `terminal` only.
    assert!(
        rig.ask(AGENT_A, TERMINAL_LIST_SESSIONS, json!({}))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn profiles_are_listed_with_the_default_and_without_their_command_line() {
    let rig = rig(true);
    let list = rig
        .ask(AGENT_A, TERMINAL_LIST_PROFILES, json!({ "v": 1 }))
        .await
        .unwrap();
    assert_eq!(
        list,
        json!({ "profiles": [{ "id": "sh", "name": "Shell", "icon": "terminal",
            "source": "detected", "default": true }], "chosenMissing": false })
    );
    *rig.settings.lock().unwrap() = json!({ "defaultProfile": "gone" });
    let list = rig
        .ask(PERSON, TERMINAL_LIST_PROFILES, json!({ "refresh": true }))
        .await
        .unwrap();
    assert_eq!(list["chosenMissing"], true);
    assert_eq!(list["profiles"][0]["default"], true, "the fallback");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_session_is_listed_to_agents_only_when_asked_and_closed_by_the_person() {
    let rig = rig(true);
    let made = rig.ask(
        PERSON,
        TERMINAL_CREATE,
        json!({ "name": "dev", "cols": 80, "rows": 24 }),
    );
    let made = made.await.unwrap();
    let id = made["session"].clone();
    assert_eq!(made["link"], format!("terminal:{}", id.as_str().unwrap()));
    assert_eq!(made["profile"], "sh");
    assert_eq!(
        Path::new(made["cwd"].as_str().unwrap()),
        rig.workspace.path()
    );

    let mine = rig.sessions(PERSON, false).await;
    assert_eq!(mine.len(), 1);
    let s = &mine[0];
    assert_eq!(
        (s["session"].clone(), s["name"].clone()),
        (id.clone(), json!("dev"))
    );
    assert_eq!(
        (s["cols"].clone(), s["rows"].clone()),
        (json!(80), json!(24))
    );
    assert_eq!(s["owner"], json!({ "kind": "person" }));
    assert_eq!(
        (s["access"].clone(), s["share"].clone()),
        (json!("owner"), json!("none"))
    );
    assert_eq!(
        (s["state"].clone(), s["held"].clone()),
        (json!("running"), json!(false))
    );
    // Nothing typed: idle, or unknown while cmd has not drawn its prompt yet; never `true`.
    let busy = &s["busy"];
    assert!(busy == false || busy.is_null(), "{s}");
    assert!(s.get("exitCode").is_none(), "{s}");

    assert!(rig.sessions(AGENT_A, false).await.is_empty(), "not shared");
    let all = rig.sessions(AGENT_A, true).await;
    assert_eq!(all[0]["access"], "none", "listed, no output");
    refused(rig.close(AGENT_A, &id).await, REFUSED, "has not shared");

    assert_eq!(rig.close(PERSON, &id).await.unwrap()["ended"], true);
    assert!(rig.sessions(PERSON, true).await.is_empty());
    refused(rig.close(PERSON, &id).await, REFUSED, "no terminal session");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_session_is_its_conversations_and_not_anothers() {
    let rig = rig(true);
    let made = rig.agent_create(AGENT_A, A, json!({})).await.unwrap();
    let id = made["session"].clone();
    assert_eq!(
        Path::new(made["cwd"].as_str().unwrap()),
        rig.work.path(),
        "its working folder"
    );

    let theirs = rig.sessions(AGENT_A, false).await;
    assert_eq!(
        theirs[0]["owner"],
        json!({ "kind": "agent", "conversation": A })
    );
    assert_eq!(theirs[0]["access"], "owner");
    assert!(rig.sessions(AGENT_B, false).await.is_empty());
    assert_eq!(rig.sessions(AGENT_B, true).await[0]["access"], "none");
    assert_eq!(rig.sessions(PERSON, false).await[0]["access"], "owner");
    refused(rig.close(AGENT_B, &id).await, REFUSED, "has not shared");

    assert_eq!(rig.close(AGENT_A, &id).await.unwrap()["ended"], true);
    assert!(rig.sessions(PERSON, true).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_approval_mode_holds_an_agents_creation_for_the_person() {
    let rig = rig(true);
    let plugin = rig.access.plugin.clone();
    {
        let call = rig.desk.begin(&conv(A), &plugin, true);
        let held = rig
            .ask(AGENT_A, TERMINAL_CREATE, json!({ "profile": "sh" }))
            .await;
        refused(
            held,
            REFUSED,
            "holds this call until the person allows the terminal",
        );
        let hold = call.take().unwrap();
        assert_eq!(
            (hold.profile.as_str(), hold.profile_name.as_str()),
            ("sh", "Shell")
        );
        assert_eq!(Path::new(&hold.cwd), rig.work.path());
        assert_eq!(hold.argv, shell().argv);
    }
    assert!(
        rig.sessions(PERSON, true).await.is_empty(),
        "nothing started"
    );
    let no_call = rig.ask(AGENT_A, TERMINAL_CREATE, json!({})).await;
    refused(no_call, REFUSED, "only during its tool call");
    // The person is never asked.
    let _call = rig.desk.begin(&conv(A), &plugin, true);
    assert!(rig.ask(PERSON, TERMINAL_CREATE, json!({})).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_and_folders_bound_what_an_agent_creates() {
    let rig = rig(true);
    *rig.settings.lock().unwrap() = json!({ "agentsMayCreate": false });
    refused(
        rig.agent_create(AGENT_A, A, json!({})).await,
        REFUSED,
        "agentsMayCreate",
    );

    *rig.settings.lock().unwrap() = json!({ "maxSessions": 1, "shareNewSessions": "read" });
    let outside = tempfile::tempdir().unwrap();
    let away = json!({ "cwd": outside.path() });
    refused(
        rig.agent_create(AGENT_B, B, away.clone()).await,
        REFUSED,
        "outside the workspace",
    );
    refused(
        rig.agent_create(AGENT_A, A, json!({ "cwd": ".." })).await,
        REFUSED,
        "outside",
    );
    refused(
        rig.agent_create(AGENT_A, A, json!({ "cols": 10 })).await,
        INVALID_PARAMS,
        "columns",
    );
    refused(
        rig.agent_create(AGENT_A, A, json!({ "profile": "zsh" }))
            .await,
        INVALID_PARAMS,
        "no profile",
    );

    // The person may start anywhere; the setting shares their session for reading.
    let made = rig.ask(PERSON, TERMINAL_CREATE, away).await.unwrap();
    assert_eq!(rig.sessions(AGENT_A, false).await[0]["access"], "read");
    refused(
        rig.ask(PERSON, TERMINAL_CREATE, json!({})).await,
        REFUSED,
        "1 terminal sessions",
    );
    rig.close(PERSON, &made["session"]).await.unwrap();
    std::fs::create_dir(rig.workspace.path().join("sub")).unwrap();
    let inside = rig
        .agent_create(AGENT_B, B, json!({ "cwd": "sub" }))
        .await
        .unwrap();
    assert!(inside["cwd"].as_str().unwrap().ends_with("sub"), "{inside}");
    rig.close(AGENT_B, &inside["session"]).await.unwrap();
}

/// A network `cwd` is refused from its text, before any card or disk access (Windows would
/// send the person's NTLM hash to the server named); a local one is resolved only after the
/// approval.
#[tokio::test(flavor = "multi_thread")]
async fn a_network_cwd_is_refused_before_the_card_and_the_disk() {
    let rig = rig(true);
    let plugin = rig.access.plugin.clone();
    for cwd in [
        r"\\papote-test.invalid\share",
        "//papote-test.invalid/share",
        r"\\?\UNC\papote-test.invalid\share",
        r"/\papote-test.invalid\share",
        r" \\papote-test.invalid\share",
    ] {
        let call = rig.desk.begin(&conv(A), &plugin, true);
        let asked = rig
            .ask(AGENT_A, TERMINAL_CREATE, json!({ "cwd": cwd }))
            .await;
        refused(asked, INVALID_PARAMS, "network path");
        assert!(call.take().is_none(), "no card for {cwd}");
        drop(call);
        let person = rig.ask(PERSON, TERMINAL_CREATE, json!({ "cwd": cwd }));
        refused(person.await, INVALID_PARAMS, "network path");
    }
    // A folder that does not exist is held for the person first: the disk is read only once
    // the creation may go ahead.
    let call = rig.desk.begin(&conv(A), &plugin, true);
    let missing = rig
        .ask(AGENT_A, TERMINAL_CREATE, json!({ "cwd": "missing" }))
        .await;
    refused(missing, REFUSED, "holds this call");
    let hold = call.take().unwrap();
    assert_eq!(Path::new(&hold.cwd), rig.work.path().join("missing"));
}
