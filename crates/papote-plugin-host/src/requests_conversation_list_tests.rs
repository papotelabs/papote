//! `conversation.list` behind `conversations.read`, and `conversations.changed` to the views of
//! the plugins granted it, with a host whose grants the tests change.

use super::*;
use crate::{Catalog, Host};
use async_trait::async_trait;
use papote_core::fakes::RecordingSink;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::conversation_list::{ConversationList, TurnCaps};
use papote_core::plugin::conversation_tags::FoundConversation;
use papote_core::time::Timestamp;
use std::sync::Mutex;

/// The core's answerer: records the workspace and query of each list.
#[derive(Default)]
struct Lists(Mutex<Vec<(String, ConversationQuery)>>);

impl Lists {
    fn asked(&self) -> Vec<(String, ConversationQuery)> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

#[async_trait]
impl PluginConversations for Lists {
    async fn workspace_name(&self, _ws: &WorkspaceSlug) -> Option<String> {
        None
    }

    async fn change_tags(
        &self,
        _ws: &WorkspaceSlug,
        _conversation: &ConversationId,
        _plugin: &PluginId,
        _change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        Err(TagRefusal::NoCaller)
    }

    async fn find_tagged(
        &self,
        _ws: &WorkspaceSlug,
        _plugin: &PluginId,
        _bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        Ok(Vec::new())
    }

    async fn list_conversations(
        &self,
        ws: &WorkspaceSlug,
        query: &ConversationQuery,
    ) -> Result<ConversationList, TagRefusal> {
        let asked = (ws.to_string(), query.clone());
        self.0.lock().unwrap_or_else(|p| p.into_inner()).push(asked);
        Ok(ConversationList {
            conversations: Vec::new(),
            total: 0,
            caps: TurnCaps {
                max_steps_per_turn: 7,
                max_cost_per_turn: 0.5,
            },
        })
    }
}

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap_or_else(|e| panic!("{e}"))
}

fn id(s: &str) -> PluginId {
    PluginId::parse(s).unwrap_or_else(|e| panic!("{e}"))
}

struct Setup {
    host: Host,
    core: Arc<Lists>,
    sink: Arc<RecordingSink>,
    _dir: tempfile::TempDir,
}

impl Setup {
    /// `plugin`'s grant, holding `conversations.read` or not.
    fn grant(&self, plugin: &str, granted: bool) -> PluginGrant {
        let found = self.host.found();
        let m = found.valid.iter().find(|m| m.id.as_str() == plugin);
        let m = m.unwrap_or_else(|| panic!("{plugin} is found"));
        let mut grant = PluginGrant::of(m, Timestamp(0));
        grant.permissions.host.clear();
        if granted {
            grant
                .permissions
                .host
                .push(HostCapability::ConversationsRead);
        }
        grant
    }

    /// `plugin`'s runner relays `conversation.list` with `params`.
    async fn list(&self, plugin: &str, params: Value) -> Answer {
        let access =
            self.host
                .inner
                .conversation_access(&slug("dev"), &id(plugin), &Callers::default());
        let params = json!({ "serving": null, "params": params });
        relayed(access, LIST.into(), params).await
    }
}

/// `board` and `notes`, found and added to `dev`, `board` granted `conversations.read`.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    for plugin in ["board", "notes"] {
        let folder = dir.path().join("plugins").join(plugin);
        std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
        let manifest = json!({
            "id": plugin, "name": plugin, "category": "Tools", "version": "1.0.0", "api": 1,
            "permissions": ["capability:conversations.read"]
        });
        std::fs::write(folder.join("plugin.json"), manifest.to_string())
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
    let core = Arc::new(Lists::default());
    host.set_conversations(core.clone());
    let s = Setup {
        host,
        core,
        sink,
        _dir: dir,
    };
    let grants = vec![s.grant("board", true), s.grant("notes", false)];
    s.host.set_added(&slug("dev"), grants);
    s
}

#[tokio::test]
async fn a_granted_plugin_lists_its_own_workspace_with_the_query_checked() {
    let s = setup();
    let params = json!({ "states": ["needs-you"], "tag": "PR ready", "limit": 5 });
    let answer = s.list("board", params).await;
    assert_eq!(
        answer,
        Ok(json!({ "conversations": [], "total": 0,
            "caps": { "maxStepsPerTurn": 7, "maxCostPerTurn": 0.5 } }))
    );
    let asked = s.core.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, "dev", "the host's workspace, never the params'");
    assert_eq!(asked[0].1.tag.as_deref(), Some("pr-ready"));
    assert_eq!(asked[0].1.limit, 5);
    // A workspace named in the params is refused, not obeyed.
    let named = json!({ "workspace": "other" });
    let refused = s.list("board", named).await;
    assert!(matches!(refused, Err((INVALID_PARAMS, _))), "{refused:?}");
    let bad = s.list("board", json!({ "limit": 0 })).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    assert_eq!(s.core.asked().len(), 1);
    assert!(
        s.sink.activities().is_empty(),
        "an answered list is not logged"
    );
}

#[tokio::test]
async fn without_the_grant_the_list_is_refused_and_logged() {
    let s = setup();
    let refused = s.list("notes", json!({})).await;
    assert!(
        matches!(&refused, Err((REFUSED, m)) if m.contains("conversations.read")),
        "{refused:?}"
    );
    // Taken back while it runs: the next request is refused too.
    s.host
        .set_added(&slug("dev"), vec![s.grant("board", false)]);
    let revoked = s.list("board", json!({})).await;
    assert!(matches!(revoked, Err((REFUSED, _))), "{revoked:?}");
    assert!(s.core.asked().is_empty(), "the core is never asked");
    let logged = s.sink.activities();
    assert_eq!(logged.len(), 2);
    assert!(logged.iter().all(|a| a.outcome == ActivityOutcome::Refused
        && a.interface == ActivityInterface::Conversation
        && a.target == LIST));
    // The refusing access of the other families' tests refuses it as well.
    let none = ConversationAccess::refusing(slug("dev"), id("board"));
    let answer = relayed(none, LIST.into(), json!({ "serving": null, "params": {} })).await;
    assert!(matches!(answer, Err((REFUSED, _))), "{answer:?}");
}

#[tokio::test]
async fn the_change_reaches_the_granted_plugins_views_of_that_workspace_only() {
    let s = setup();
    s.host.conversations_changed(&slug("dev"));
    s.host.conversations_changed(&slug("other"));
    let told: Vec<(String, String, String, Value)> = s
        .sink
        .events()
        .into_iter()
        .map(|e| {
            (
                e.workspace.to_string(),
                e.plugin.to_string(),
                e.name,
                e.data,
            )
        })
        .collect();
    assert_eq!(
        told,
        [(
            "dev".into(),
            "board".into(),
            "conversations.changed".into(),
            Value::Null
        )]
    );
    // Its grant taken back: nobody is told.
    s.host
        .set_added(&slug("dev"), vec![s.grant("board", false)]);
    s.host.conversations_changed(&slug("dev"));
    assert_eq!(s.sink.events().len(), 1);
}
