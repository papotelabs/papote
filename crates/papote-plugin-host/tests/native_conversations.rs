//! A native (power) plugin knows its workspace and its own folders (`initialize`'s and each
//! `tools/call`'s `_meta`), and tags the conversation whose tool call it serves
//! (`conversation.tags.set`): the host names that conversation from its table of messages in
//! flight, never from the params, refuses any other message, and logs each change in Activity;
//! `conversation.find` and `conversation.propose` are answered from any message; a `notify`
//! reaches the core at most five a minute, each logged. The core's side is a recording fake here
//! (its rules are the engine's tests'). Node must be on the PATH: the plugin is the
//! `conversations/linker` fixture.

use async_trait::async_trait;
use papote_core::fakes::RecordingSink;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::conversation_tags::{
    FoundConversation, PluginConversations, TagChange, TagRefusal,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::plugin_asks::{AskRefusal, PluginNote, Proposal};
use papote_core::plugin::{ConversationRef, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const A: &str = "c_01JD3X9A2K0000000000000000";
const B: &str = "c_01JD3X9A2K0000000000000001";

/// The core's side: records each change, answers the tags added, names the workspace; records
/// each proposal (refusing the agent `nobody`, as a workspace without it) and each note.
#[derive(Default)]
struct Core {
    changes: Mutex<Vec<(ConversationId, String, TagChange)>>,
    proposed: Mutex<Vec<(String, Proposal)>>,
    notes: Mutex<Vec<(String, PluginNote)>>,
}

#[async_trait]
impl PluginConversations for Core {
    async fn workspace_name(&self, ws: &WorkspaceSlug) -> Option<String> {
        (ws.as_str() == "dev").then(|| "Dev work".to_owned())
    }

    async fn change_tags(
        &self,
        _ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        let row = (conversation.clone(), plugin.to_string(), change.clone());
        self.changes.lock().unwrap().push(row);
        Ok(change.add.iter().map(|t| format!("{plugin}:{t}")).collect())
    }

    async fn find_tagged(
        &self,
        _ws: &WorkspaceSlug,
        plugin: &PluginId,
        bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        Ok(vec![FoundConversation {
            id: ConversationId::parse(A).unwrap(),
            title: format!("{plugin}:{bare}"),
        }])
    }

    async fn propose(
        &self,
        _ws: &WorkspaceSlug,
        plugin: &PluginId,
        proposal: &Proposal,
    ) -> Result<ConversationId, AskRefusal> {
        if proposal.agent == "nobody" {
            return Err(AskRefusal::Invalid("no agent `nobody`".into()));
        }
        let row = (plugin.to_string(), proposal.clone());
        self.proposed.lock().unwrap().push(row);
        Ok(ConversationId::parse(B).unwrap())
    }

    async fn notify(
        &self,
        _ws: &WorkspaceSlug,
        plugin: &PluginId,
        note: &PluginNote,
    ) -> Result<(), AskRefusal> {
        let row = (plugin.to_string(), note.clone());
        self.notes.lock().unwrap().push(row);
        Ok(())
    }
}

struct World {
    host: Host,
    core: Arc<Core>,
    activity: Arc<RecordingSink>,
    app: PathBuf,
    work: PathBuf,
    _dir: tempfile::TempDir,
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn linker() -> PluginId {
    PluginId::parse("linker").unwrap()
}

fn world() -> World {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/conversations");
    let (catalog, warnings) = Catalog::load(&[fixtures]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let dir = tempfile::tempdir().unwrap();
    let (app, work) = (dir.path().join("app"), dir.path().join("work"));
    std::fs::create_dir_all(&work).unwrap();
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: app.clone(),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let activity = Arc::new(RecordingSink::default());
    let host = Host::with_sandbox(
        catalog,
        activity.clone(),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let core = Arc::new(Core::default());
    host.set_conversations(core.clone());
    host.set_workspace_folder(&ws(), Some(work.clone()));
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    World {
        host,
        core,
        activity,
        app,
        work,
        _dir: dir,
    }
}

impl World {
    /// The tool `tool` with `args`, called by conversation `id`: the plugin's answer.
    async fn call(&self, id: &str, tool: &str, args: Value) -> Value {
        let id = ConversationId::parse(id).unwrap();
        let caller = ConversationRef {
            id: &id,
            title: "Link issues",
        };
        let (ws, plugin) = (ws(), linker());
        let call = self
            .host
            .call_tool_titled(caller, Some(&self.work), &ws, &plugin, tool, &args);
        let outcome = tokio::time::timeout(Duration::from_secs(30), call)
            .await
            .expect("answered in time")
            .unwrap();
        serde_json::from_str(&outcome.content)
            .unwrap_or_else(|e| panic!("{e}: {}", outcome.content))
    }

    /// The handler `handler` called from a view: the plugin's answer.
    async fn view(&self, handler: &str, args: Value) -> Value {
        let ws = ws();
        let call = self.host.call_view(&ws, "linker", None, handler, args);
        tokio::time::timeout(Duration::from_secs(30), call)
            .await
            .expect("answered in time")
            .unwrap()
    }

    fn changes(&self) -> Vec<(ConversationId, String, TagChange)> {
        self.core.changes.lock().unwrap().clone()
    }

    /// The tag changes and proposals logged in Activity: target, outcome and reason.
    fn logged(&self) -> Vec<(String, ActivityOutcome, Option<String>)> {
        self.logged_as(ActivityInterface::Conversation)
    }

    /// What Activity logged under `interface`: target, outcome and reason.
    fn logged_as(
        &self,
        interface: ActivityInterface,
    ) -> Vec<(String, ActivityOutcome, Option<String>)> {
        self.activity
            .activities()
            .into_iter()
            .filter(|a| a.interface == interface)
            .inspect(|a| {
                assert_eq!(a.workspace, ws());
                assert_eq!(a.plugin.to_string(), "linker");
            })
            .map(|a| (a.target, a.outcome, a.reason))
            .collect()
    }
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[tokio::test]
async fn initialize_and_each_tool_call_carry_the_workspace_and_the_plugins_folders() {
    let w = world();
    let said = w.call(A, "meta", json!({})).await;
    assert_eq!(
        said["call"]["papote/workspace"],
        json!({ "slug": "dev", "name": "Dev work" })
    );
    assert_eq!(said["call"]["papote/conversation"]["id"], A);
    let init = &said["initialize"];
    assert_eq!(
        init["papote/workspace"],
        json!({ "slug": "dev", "name": "Dev work", "folder": shown(&w.work) })
    );
    let own = |kind: &str| shown(&w.app.join(kind).join("dev").join("linker"));
    assert_eq!(
        init["papote/folders"],
        json!({ "data": own("plugin-data"), "cache": own("plugin-cache") })
    );
    assert!(init["papote/settings"].is_object(), "{init}");
}

#[tokio::test]
async fn a_tool_call_tags_its_own_conversation_and_no_other() {
    let w = world();
    let said = w.call(A, "tag", json!({ "add": ["Issue 7"] })).await;
    assert_eq!(said, json!({ "result": { "tags": ["linker:Issue 7"] } }));
    let said = w.call(B, "tag", json!({ "remove": ["issue-7"] })).await;
    assert!(said["result"].is_object(), "{said}");
    // A forged id (no message in flight has it) names no conversation.
    let forged = w
        .call(A, "tag", json!({ "add": ["x"], "serving": 999 }))
        .await;
    assert_eq!(forged["error"]["code"], -32001, "{forged}");
    let words = forged["error"]["message"].as_str().unwrap();
    assert!(words.starts_with("no conversation is calling"), "{words}");

    let changes = w.changes();
    let named: Vec<(String, &str)> = changes
        .iter()
        .map(|(c, p, _)| (c.to_string(), p.as_str()))
        .collect();
    assert_eq!(named, [(A.to_owned(), "linker"), (B.to_owned(), "linker")]);
    assert_eq!(changes[0].2.add, ["Issue 7"]);
    assert_eq!(changes[1].2.remove, ["issue-7"]);
    assert_eq!(
        w.logged(),
        vec![
            (
                A.to_owned(),
                ActivityOutcome::Allowed,
                Some("added Issue 7".into())
            ),
            (
                B.to_owned(),
                ActivityOutcome::Allowed,
                Some("removed issue-7".into())
            ),
            (
                "no conversation".to_owned(),
                ActivityOutcome::Refused,
                Some(words.to_owned())
            ),
        ]
    );
}

#[tokio::test]
async fn a_view_may_find_but_not_tag() {
    let w = world();
    let refused = w.view("tagFromView", json!({})).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    assert!(w.changes().is_empty());
    let found = w.view("findFromView", json!({ "tag": "issue-7" })).await;
    assert_eq!(
        found,
        json!({ "result": { "conversations": [{ "id": A, "title": "linker:issue-7" }] } })
    );
    let found = w.call(B, "find", json!({ "tag": "issue-7" })).await;
    assert_eq!(found["result"]["conversations"][0]["id"], A);
}

#[tokio::test]
async fn a_plugin_proposes_a_conversation_from_a_tool_call_or_a_view() {
    let w = world();
    let asked = json!({ "agent": "merger", "task": "Merge PR 12\nIt is green." });
    let said = w.call(A, "propose", asked).await;
    assert_eq!(said, json!({ "result": { "conversation": B } }));
    let from_view = json!({ "agent": "merger", "task": "Fix CI", "title": "CI red" });
    let said = w.view("proposeFromView", from_view).await;
    assert_eq!(said, json!({ "result": { "conversation": B } }));
    // Bad params and an agent the workspace lacks: `-32602`, nothing proposed.
    let no_task = w.call(A, "propose", json!({ "agent": "merger" })).await;
    assert_eq!(no_task["error"]["code"], -32602, "{no_task}");
    let nobody = w
        .call(A, "propose", json!({ "agent": "nobody", "task": "t" }))
        .await;
    assert_eq!(nobody["error"]["code"], -32602, "{nobody}");

    let proposed = w.core.proposed.lock().unwrap().clone();
    let tasks: Vec<(&str, &str, &str)> = proposed
        .iter()
        .map(|(p, x)| (p.as_str(), x.agent.as_str(), x.task.as_str()))
        .collect();
    assert_eq!(
        tasks,
        [
            ("linker", "merger", "Merge PR 12\nIt is green."),
            ("linker", "merger", "Fix CI")
        ]
    );
    let logged = w.logged();
    assert_eq!(logged.len(), 4, "{logged:?}");
    assert_eq!(
        logged[0],
        (
            B.to_owned(),
            ActivityOutcome::Allowed,
            Some("proposed for merger: Merge PR 12".into())
        )
    );
    assert_eq!(logged[1].2.as_deref(), Some("proposed for merger: CI red"));
    assert!(
        logged[2..]
            .iter()
            .all(|(t, o, _)| t == "no conversation" && *o == ActivityOutcome::Refused),
        "{logged:?}"
    );
}

#[tokio::test]
async fn a_backends_notify_reaches_the_core_five_a_minute_and_is_logged() {
    let w = world();
    let note = |title: &str, link: &str| json!({ "title": title, "action": { "label": "Open", "link": link } });
    let notes = json!([
        note("CI failed", "/w/dev?c=c_1"),
        note("Elsewhere", "/w/other"),
        note("Three", "/w/dev"),
        { "title": "Four" },
        { "title": "Five", "body": "more" },
        { "title": "Six, dropped" },
        { "title": "Seven, dropped" },
    ]);
    let said = w.call(A, "note", json!({ "notes": notes })).await;
    assert_eq!(said, json!({ "sent": 7 }));
    // Handed to the core on tasks of their own: wait for the five that fit.
    let logged = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let logged = w.logged_as(ActivityInterface::Notify);
            if logged.len() >= 5 {
                return logged;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("five logged");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        w.logged_as(ActivityInterface::Notify).len(),
        5,
        "two dropped"
    );
    let mut titles: Vec<&str> = logged.iter().map(|(t, _, _)| t.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["CI failed", "Elsewhere", "Five", "Four", "Three"]);
    let refused: Vec<_> = logged
        .iter()
        .filter(|(_, o, _)| *o == ActivityOutcome::Refused)
        .collect();
    assert_eq!(refused.len(), 1, "{logged:?}");
    assert_eq!(refused[0].0, "Elsewhere");
    let why = refused[0].2.as_deref().unwrap_or_default();
    assert!(why.contains("leaves workspace dev"), "{why}");
    let mut shown: Vec<String> = w
        .core
        .notes
        .lock()
        .unwrap()
        .iter()
        .map(|(p, n)| format!("{p}: {}", n.title))
        .collect();
    shown.sort_unstable();
    assert_eq!(
        shown,
        [
            "linker: CI failed",
            "linker: Five",
            "linker: Four",
            "linker: Three"
        ]
    );
}
