//! `papote.create_workspace` over the fakes: the folder asked of the server, the workspace
//! recorded, the calling conversation moved mid-turn, and every refusal an error result.

use super::{World, world};
use crate::conversation::ConversationState;
use crate::create_workspace::{
    Cleanup, FolderError, FolderPlan, GIT_MISSING, MadeFolder, WorkspaceFolders,
};
use crate::engine::home::OUTSIDE_WORKSPACE_NOTE;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::message::Block;
use crate::store::Store;
use crate::tools::core_tools_for;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The server's folder work, scripted: what it was asked, and what it answers.
#[derive(Default)]
struct FakeFolders {
    root: Option<String>,
    /// Answered by `make`; `None` makes the plan's own path, made fresh.
    answer: Mutex<Option<Result<MadeFolder, FolderError>>>,
    made: Mutex<Vec<FolderPlan>>,
    discarded: Mutex<Vec<MadeFolder>>,
}

#[async_trait]
impl WorkspaceFolders for FakeFolders {
    async fn root(&self) -> Option<String> {
        self.root.clone()
    }

    async fn make(&self, plan: &FolderPlan) -> Result<MadeFolder, FolderError> {
        self.made.lock().unwrap().push(plan.clone());
        if let Some(answer) = self.answer.lock().unwrap().take() {
            return answer;
        }
        let path = match plan {
            FolderPlan::New { path }
            | FolderPlan::Open { path }
            | FolderPlan::Clone { path, .. } => path.clone(),
        };
        Ok(MadeFolder {
            path,
            cleanup: Cleanup::Remove,
        })
    }

    async fn discard(&self, made: &MadeFolder) {
        self.discarded.lock().unwrap().push(made.clone());
    }

    async fn trash(&self, _path: &str) -> Result<(), FolderError> {
        Err(FolderError::Failed("not used by these tests".into()))
    }
}

fn root() -> String {
    if cfg!(windows) {
        r"C:\Users\me\Papote".into()
    } else {
        "/home/me/Papote".into()
    }
}

/// A world whose conversation is outside any workspace, its engine wired to `folders`.
fn home_world(folders: &Arc<FakeFolders>) -> World {
    let w = world();
    let engine = w.restarted().with_workspace_folders(folders.clone());
    let conv = block_on(engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    World { engine, conv, ..w }
}

fn folders() -> Arc<FakeFolders> {
    Arc::new(FakeFolders {
        root: Some(root()),
        ..Default::default()
    })
}

/// The content and error flag of the turn's tool results, in order.
fn results(w: &World) -> Vec<(String, bool)> {
    w.messages()
        .into_iter()
        .flat_map(|m| m.blocks)
        .filter_map(|b| match b {
            Block::ToolResult {
                content, is_error, ..
            } => Some((content, is_error)),
            _ => None,
        })
        .collect()
}

fn call(w: &World, input: Value) {
    w.provider
        .push_tool_call("toolu_1", "papote__create_workspace", input);
    w.provider.push_text("Done.");
    w.send("Plan my meals");
}

#[test]
fn a_new_workspace_is_made_in_the_root_and_the_conversation_moves_into_it_mid_turn() {
    let f = folders();
    let w = home_world(&f);
    call(
        &w,
        json!({ "name": "Diet plan", "folder": { "kind": "new" } }),
    );

    let slug = WorkspaceSlug::parse("diet-plan").unwrap();
    let path = Path::new(&root()).join("diet-plan").display().to_string();
    assert_eq!(
        *f.made.lock().unwrap(),
        [FolderPlan::New { path: path.clone() }]
    );
    let ws = block_on(w.store.workspace(&slug)).unwrap().unwrap();
    assert_eq!(
        (ws.name.as_str(), ws.folder.as_deref()),
        ("Diet plan", Some(path.as_str()))
    );
    let conv = w.conversation();
    assert_eq!(conv.workspace.as_ref(), Some(&slug));
    assert_eq!(conv.state, ConversationState::YourTurn);
    let (content, is_error) = results(&w).remove(0);
    assert!(!is_error, "{content}");
    assert!(content.contains("\"Diet plan\""), "{content}");
    assert!(content.contains("slug diet-plan"), "{content}");
    assert!(content.contains(&path), "{content}");

    // The next step of the same turn is the workspace's.
    let requests = w.provider.requests();
    let tools =
        |i: usize| -> Vec<String> { requests[i].tools.iter().map(|t| t.name.clone()).collect() };
    let outside: Vec<String> = core_tools_for(false).into_iter().map(|t| t.name).collect();
    let inside: Vec<String> = core_tools_for(true)
        .into_iter()
        .map(|t| t.name)
        // Offered only by an engine with link ports, which this one has not.
        .filter(|n| n != "papote__link_mcp")
        .collect();
    assert_eq!(tools(0), outside);
    assert_eq!(tools(1), inside);
    assert!(requests[0].system.contains(OUTSIDE_WORKSPACE_NOTE));
    assert!(!requests[1].system.contains(OUTSIDE_WORKSPACE_NOTE));
    // Its header was published on the workspace's topic and the list.
    let dev = block_on(w.engine.workspace_snapshot(&slug)).unwrap();
    assert!(dev.conversations.contains_key(&w.conv));
    let all = block_on(w.engine.workspaces_snapshot()).unwrap();
    assert!(all.workspaces.contains_key(&slug));
}

#[test]
fn a_taken_name_gets_the_next_slug_and_its_folder() {
    let f = folders();
    let w = home_world(&f);
    // The world's own workspace is `dev`.
    call(&w, json!({ "name": "Dev", "folder": { "kind": "new" } }));
    let path = Path::new(&root()).join("dev-2").display().to_string();
    assert_eq!(*f.made.lock().unwrap(), [FolderPlan::New { path }]);
    assert_eq!(
        w.conversation().workspace,
        Some(WorkspaceSlug::parse("dev-2").unwrap())
    );
}

#[test]
fn open_and_clone_pass_their_folder_and_url() {
    let f = folders();
    let w = home_world(&f);
    let mine = Path::new(&root()).join("site").display().to_string();
    call(
        &w,
        json!({ "name": "Site", "folder": { "kind": "open", "path": mine } }),
    );
    assert_eq!(
        f.made.lock().unwrap().pop(),
        Some(FolderPlan::Open { path: mine })
    );

    let w = home_world(&f);
    call(
        &w,
        json!({ "name": "Papote", "folder": { "kind": "clone", "url": "https://h/papote.git" } }),
    );
    let path = Path::new(&root()).join("papote").display().to_string();
    assert_eq!(
        f.made.lock().unwrap().pop(),
        Some(FolderPlan::Clone {
            url: "https://h/papote.git".into(),
            path
        })
    );
    let (content, _) = results(&w).remove(0);
    assert!(content.contains("Cloned https://h/papote.git"), "{content}");
}

#[test]
fn a_folder_refused_is_an_error_result_and_nothing_moves() {
    let f = folders();
    *f.answer.lock().unwrap() = Some(Err(FolderError::GitMissing));
    let w = home_world(&f);
    call(
        &w,
        json!({ "name": "R", "folder": { "kind": "clone", "url": "https://h/r" } }),
    );
    assert_eq!(results(&w), [(GIT_MISSING.to_owned(), true)]);
    assert_eq!(w.conversation().workspace, None);
    let r = WorkspaceSlug::parse("r").unwrap();
    assert!(block_on(w.store.workspace(&r)).unwrap().is_none());
}

#[test]
fn a_workspace_not_recorded_undoes_its_folder() {
    let f = folders();
    // A blank folder: the engine refuses to record it, after the server made it.
    let made = MadeFolder {
        path: "  ".into(),
        cleanup: Cleanup::Empty,
    };
    *f.answer.lock().unwrap() = Some(Ok(made.clone()));
    let w = home_world(&f);
    call(&w, json!({ "name": "X", "folder": { "kind": "new" } }));
    assert_eq!(*f.discarded.lock().unwrap(), [made]);
    assert!(results(&w)[0].1);
    assert_eq!(w.conversation().workspace, None);
}

#[test]
fn bad_params_and_a_missing_root_are_error_results_before_any_folder_work() {
    let f = Arc::new(FakeFolders::default());
    let w = home_world(&f);
    call(&w, json!({ "name": "X", "folder": { "kind": "new" } }));
    let (content, is_error) = results(&w).remove(0);
    assert!(is_error && content.contains("folder.path"), "{content}");

    let w = home_world(&f);
    call(
        &w,
        json!({ "name": "X", "folder": { "kind": "open", "path": "rel" } }),
    );
    let (content, is_error) = results(&w).remove(0);
    assert!(
        is_error && content.contains("not an absolute path"),
        "{content}"
    );
    assert!(f.made.lock().unwrap().is_empty());
}

#[test]
fn in_a_workspace_the_tool_is_unknown() {
    let f = folders();
    let w = world();
    let engine = w.restarted().with_workspace_folders(f.clone());
    let w = World { engine, ..w };
    call(&w, json!({ "name": "X", "folder": { "kind": "new" } }));
    let (content, is_error) = results(&w).remove(0);
    assert!(is_error && content.contains("unknown tool"), "{content}");
    assert!(f.made.lock().unwrap().is_empty());
    assert_eq!(w.conversation().workspace, Some(w.slug.clone()));
}

#[test]
fn without_the_servers_folders_the_call_is_refused() {
    let w = world();
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv, ..w };
    call(
        &w,
        json!({ "name": "X", "folder": { "kind": "open", "path": root() } }),
    );
    let (content, is_error) = results(&w).remove(0);
    assert!(
        is_error && content.contains("cannot be created here"),
        "{content}"
    );
    assert_eq!(w.conversation().workspace, None);
}
