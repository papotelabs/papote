//! An end action's `<handler>.end` (`PluginHost::call_end_handler`) lets the plugin attach a
//! conversation item (`conversation.meta.set`) to the conversation whose End the person pressed,
//! which the host knows from its own call and never from the params; any other handler call (the
//! core's or a view's) names no conversation. The core's side is a recording fake here. Node must
//! be on the PATH: the plugin is the `conversations/linker` fixture.

use async_trait::async_trait;
use papote_core::conversation_meta::{MetaChange, MetaItem, MetaRefusal};
use papote_core::fakes::RecordingSink;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::conversation_tags::{
    FoundConversation, PluginConversations, TagChange, TagRefusal,
};
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const A: &str = "c_01JD3X9A2K0000000000000000";

/// Records the conversation of each item set; the rules of the core are the engine's tests'.
#[derive(Default)]
struct Core {
    set_on: Mutex<Vec<(ConversationId, bool)>>,
}

#[async_trait]
impl PluginConversations for Core {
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
        Ok(Vec::new())
    }

    async fn find_tagged(
        &self,
        _ws: &WorkspaceSlug,
        _plugin: &PluginId,
        _bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        Ok(Vec::new())
    }

    async fn change_meta(
        &self,
        _ws: &WorkspaceSlug,
        conversation: &ConversationId,
        _plugin: &PluginId,
        _change: &MetaChange,
        owned: bool,
    ) -> Result<Vec<MetaItem>, MetaRefusal> {
        self.set_on
            .lock()
            .unwrap()
            .push((conversation.clone(), owned));
        Ok(Vec::new())
    }
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn world() -> (Host, Arc<Core>, tempfile::TempDir) {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/conversations");
    let (catalog, warnings) = Catalog::load(&[fixtures]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: dir.path().join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let host = Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let core = Arc::new(Core::default());
    host.set_conversations(core.clone());
    host.set_workspace_folder(&ws(), Some(work));
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    (host, core, dir)
}

#[tokio::test]
async fn an_end_call_attaches_to_the_conversation_being_ended_and_no_other_call_does() {
    let (host, core, _dir) = world();
    let (ending, ws) = (ConversationId::parse(A).unwrap(), ws());
    let within = Duration::from_secs(30);
    let end = host.call_end_handler(&ending, &ws, "linker", "metaFromHandler", json!({}), within);
    let said: Value = tokio::time::timeout(within, end)
        .await
        .expect("answered in time")
        .unwrap();
    assert!(said["result"].is_object(), "{said}");
    assert_eq!(*core.set_on.lock().unwrap(), [(ending, false)]);

    // The core's other handler calls and a view's name no conversation: refused, nothing set.
    let plain = host.call_handler(&ws, "linker", "metaFromHandler", json!({}));
    let plain = tokio::time::timeout(within, plain).await.unwrap().unwrap();
    let view = host.call_view(&ws, "linker", None, "metaFromHandler", json!({}));
    let view = tokio::time::timeout(within, view).await.unwrap().unwrap();
    for refused in [plain, view] {
        assert_eq!(refused["error"]["code"], -32001, "{refused}");
    }
    assert_eq!(core.set_on.lock().unwrap().len(), 1);
}
