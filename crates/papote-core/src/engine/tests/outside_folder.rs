//! The folder an outside agent (Claude Code) runs in: the conversation's working folder, shared
//! with the conversation that prepared it or its own, else the workspace's; its turns and its
//! own compaction ask for the same one, so the session is found where the turns left it.

use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::working_folder::root;
use crate::conversation::{PreparedBy, SettingsPatch, WorkingFolder};
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::outside::NativeCompaction;
use crate::plugin::working_folder::join;
use crate::store::ChangeSet;
use std::path::Path;

/// `cc`'s world with a workspace folder, its conversation working in `.papote/work/a`: as one
/// prepared in its caller's folder when `shared`, else with no folder at all.
fn in_folder(shared: bool) -> Cc {
    let w = cc();
    let mut conv = w.conversation();
    let slug = conv.workspace.clone().unwrap();
    let patch = SettingsPatch {
        folder: Some(Some(root().display().to_string())),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&slug, &patch)).unwrap();
    if shared {
        let folder = WorkingFolder {
            plugin: "wt".into(),
            path: ".papote/work/a".into(),
            label: "worktree a".into(),
            details: None,
        };
        // Its owner, so the shared folder is still owned at the turn.
        let mut owner = conv.clone();
        owner.id = ConversationId::parse("c_00000000000000000000000099").unwrap();
        owner.own_working_folder = true;
        owner.working_folder = Some(Box::new(folder.clone()));
        conv.working_folder = Some(Box::new(folder));
        conv.prepared_by = Some(PreparedBy {
            conversation: owner.id.clone(),
            agent: "assistant".into(),
            shared_folder: true,
            started: false,
        });
        block_on(w.engine.ports.store.commit(ChangeSet {
            conversations: vec![owner, conv],
            ..Default::default()
        }))
        .unwrap();
    }
    w
}

fn answered(w: &Cc) {
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Hi."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Hello");
}

fn compacted_in(w: &Cc) -> Option<String> {
    w.agent
        .native
        .lock()
        .unwrap()
        .push_back(Ok(Some(NativeCompaction {
            tokens_before: None,
            cost_micros: 0,
        })));
    block_on(w.engine.compact(&w.conv, None)).unwrap();
    let asked = w.agent.compacts.lock().unwrap().clone();
    asked.last().unwrap().working_folder.clone()
}

#[test]
fn an_outside_agent_runs_in_the_folder_shared_with_its_caller() {
    let w = in_folder(true);
    answered(&w);
    let shared = join(&root(), ".papote/work/a").display().to_string();
    assert_eq!(
        w.agent.requests()[0].working_folder.as_deref(),
        Some(shared.as_str())
    );
    assert_eq!(compacted_in(&w).as_deref(), Some(shared.as_str()));
}

#[test]
fn without_a_working_folder_it_runs_in_the_workspace_folder() {
    let w = in_folder(false);
    answered(&w);
    let workspace = root().display().to_string();
    assert_eq!(
        w.agent.requests()[0].working_folder.as_deref(),
        Some(workspace.as_str())
    );
    assert_eq!(compacted_in(&w).as_deref(), Some(workspace.as_str()));
    assert!(Path::new(&workspace).is_absolute());
}
