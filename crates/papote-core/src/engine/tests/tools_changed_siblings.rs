//! The other calls that may change an outside agent's tools during a turn (wiki: Agent
//! protocol › Tools of a conversation, the Claude Code row), over the fake agent: an MCP link
//! made on its card, a plugin source added then its plugin proposed, a source read again, a
//! plugin started again, a permission granted, a called agent that adds a plugin, and a tool
//! the agent's file withholds. Each ends the segment only when the list it is offered changed.

use super::add_plugin_source_world::{ROOT, local, own_plugin, valid};
use super::agents::{Files, file, tool};
use super::link_mcp::{URL, bearer_draft, link_answer, propose, with_linking};
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::request_tool_outside::{listed, reply_to};
use super::tools_changed_outside::{dev, installed, on_level, says, script, step_of};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::fakes::{FakeClock, block_on};
use crate::plugin::added::Found;
use crate::plugin::fake::FakePlugins;
use crate::plugin::folder_sources::{
    FakeFolderSources, FolderRead, FolderSources, FoundPath, SourceEntry,
};
use crate::plugin::manifest::parse;
use crate::provider::ToolSpec;
use crate::store::{ChangeSet, Store};
use async_trait::async_trait;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub(super) const SITE: &str = "site-tools";
pub(super) const CHECK: &str = "site-tools.check";

pub(super) fn add(w: &Cc, plugin: &str) {
    let gateway = w.engine.plugin_gateway();
    let plan = block_on(gateway.add_plan(&dev(), plugin)).unwrap();
    block_on(gateway.add(&dev(), plugin, &plan)).unwrap();
}

fn with_folder(w: &Cc, folder: &str) {
    let mut ws = block_on(w.store.workspace(&dev())).unwrap().unwrap();
    ws.folder = Some(folder.into());
    let set = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();
}

/// A world on *Never ask* whose workspace has the folder [`ROOT`], its `.papote/plugin`
/// holding `site-tools`, found and listing `check` once added; the engine reads the sources
/// `sources` makes over the world's host, which read `disk`.
fn site(
    disk: &FakeFolderSources,
    sources: impl FnOnce(Arc<FakePlugins>) -> Arc<dyn FolderSources>,
) -> Cc {
    let w = installed(ApprovalMode::Never);
    with_folder(&w, ROOT);
    disk.folder(ROOT, None);
    disk.folder(own_plugin(), Some(&valid()));
    w.plugins.set_found(Found {
        valid: vec![parse(&valid()).unwrap()],
        refused: Default::default(),
    });
    w.plugins
        .set_plugin_tools(SITE, vec![tool("site-tools__check")]);
    let sources = sources(w.plugins.clone());
    w.with_engine(|e| e.with_folder_sources(sources))
}

/// Sources whose reload is a rebuilt plugin's: read again, its backend lists `lists` once its
/// start has ended.
struct Rebuilt {
    disk: Arc<FakeFolderSources>,
    plugins: Arc<FakePlugins>,
    lists: Vec<ToolSpec>,
}

#[async_trait]
impl FolderSources for Rebuilt {
    async fn canonical(&self, path: &Path) -> Result<Option<FoundPath>, String> {
        self.disk.canonical(path).await
    }
    async fn manifest_text(&self, folder: &Path) -> Result<Option<String>, String> {
        self.disk.manifest_text(folder).await
    }
    async fn sources(&self) -> Result<Vec<SourceEntry>, String> {
        self.disk.sources().await
    }
    async fn add_folder(&self, name: &str, folder: &Path) -> Result<(String, FolderRead), String> {
        self.disk.add_folder(name, folder).await
    }
    async fn reload(&self, id: &str) -> Result<FolderRead, String> {
        let read = self.disk.reload(id).await?;
        // As the host does: a new slot with no list, started in a task of its own.
        self.plugins.tools_once_settled(SITE, self.lists.clone());
        Ok(read)
    }
}

/// Sources whose added folder's plugin is found once added, as the host reads a new source: so
/// no plugin of that id is found before (which the add refuses, `id_taken`).
struct Finding {
    disk: Arc<FakeFolderSources>,
    plugins: Arc<FakePlugins>,
}

#[async_trait]
impl FolderSources for Finding {
    async fn canonical(&self, path: &Path) -> Result<Option<FoundPath>, String> {
        self.disk.canonical(path).await
    }
    async fn manifest_text(&self, folder: &Path) -> Result<Option<String>, String> {
        self.disk.manifest_text(folder).await
    }
    async fn sources(&self) -> Result<Vec<SourceEntry>, String> {
        self.disk.sources().await
    }
    async fn add_folder(&self, name: &str, folder: &Path) -> Result<(String, FolderRead), String> {
        let added = self.disk.add_folder(name, folder).await?;
        self.plugins.set_found(Found {
            valid: vec![parse(&valid()).map_err(|e| e.to_string())?],
            refused: Default::default(),
        });
        Ok(added)
    }
    async fn reload(&self, id: &str) -> Result<FolderRead, String> {
        self.disk.reload(id).await
    }
}

/// [`site`] with `site-tools` added and its folder the source `mine`; reading it again makes
/// its backend list `lists`.
pub(super) fn rebuilt(lists: Vec<ToolSpec>) -> Cc {
    let disk = Arc::new(FakeFolderSources::new());
    disk.source(local("mine", &own_plugin()));
    let w = site(&disk, |plugins| {
        Arc::new(Rebuilt {
            disk: disk.clone(),
            plugins,
            lists,
        })
    });
    add(&w, SITE);
    w
}

#[test]
fn a_link_made_on_its_card_is_listed_by_the_segment_that_follows() {
    let clock = Arc::new(FakeClock::default());
    let w = cc().with_engine(|e| with_linking(e, clock).0);
    // Even a level that never asks shows this card: the person fills it in.
    let w = on_level(w, ApprovalMode::Never);
    script(&w, &[("t1", "papote__link_mcp", propose(json!({})))]);
    let run = w.send("Link Acme.");
    let card = w.pending_card();
    assert_eq!(card.kind(), "link-mcp");
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 1, "the card ends it");

    w.agent.script(says("Linked.").to_vec());
    let answer = link_answer(Some(bearer_draft(URL)), &["search"], false);
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    let search = "acme-search.search".to_owned();
    assert!(!listed(&requests[0]).contains(&search));
    assert!(listed(&requests[1]).contains(&search));
    assert!(
        requests[1]
            .prompt
            .contains("- papote.link_mcp (call t1): result: "),
        "{}",
        requests[1].prompt
    );
}

#[test]
fn a_source_added_changes_no_tool_and_the_proposal_that_follows_does() {
    let disk = Arc::new(FakeFolderSources::new());
    let w = site(&disk, |plugins| {
        Arc::new(Finding {
            disk: disk.clone(),
            plugins,
        })
    });
    // Not found until its source is added: a plugin of that id found already is refused.
    w.plugins.set_found(Found {
        valid: Vec::new(),
        refused: Default::default(),
    });
    let mut first = step_of(&[(
        "t1",
        "papote__add_plugin_source",
        json!({ "path": ".papote/plugin" }),
    )]);
    let propose = json!({ "id": SITE, "reason": "To check the site." });
    let mut second = step_of(&[("t2", "papote__propose_plugin", propose)]);
    second.remove(0);
    first.extend(second);
    first.extend(says("I hold every result."));
    w.agent.script(first);
    w.agent.script(says("Ready.").to_vec());
    w.send("Set the site's plugin up.");

    assert_eq!(disk.added().len(), 1, "the source is added");
    let (text, is_error) = reply_to(&w, "t1").unwrap();
    assert!(!is_error, "answered in its segment: {text}");
    assert_eq!(reply_to(&w, "t2"), None, "held: the plugin's tools are new");
    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    assert!(!listed(&requests[0]).contains(&CHECK.to_owned()));
    assert!(listed(&requests[1]).contains(&CHECK.to_owned()));
}

#[test]
fn a_source_read_again_ends_the_segment_when_its_plugins_tools_changed() {
    let check = || tool("site-tools__check");
    let reworded = ToolSpec {
        description: "Checks every page.".into(),
        ..check()
    };
    // What the rebuilt backend lists, and whether that is another list.
    let cases = [
        (vec![check(), tool("site-tools__deploy")], true),
        (Vec::new(), true),
        (vec![reworded.clone()], true),
        (vec![check()], false),
    ];
    for (lists, changed) in cases {
        let w = rebuilt(lists.clone());
        script(&w, &[("t1", "papote__reload_plugin_source", json!({}))]);
        w.agent.script(says("Read again.").to_vec());
        w.send("Read the plugin again.");

        let requests = w.agent.requests();
        assert_eq!(requests.len(), 1 + usize::from(changed), "{lists:?}");
        assert_eq!(reply_to(&w, "t1").is_none(), changed, "held: {lists:?}");
        let last = requests.last().unwrap();
        // Deferred or not (the Assistant's `upfrontTools` do not name them): the same tools.
        let of_site: Vec<ToolSpec> = last
            .tools
            .iter()
            .filter(|t| t.name.starts_with("site-tools__"))
            .map(|t| t.clone().with_deferred(false))
            .collect();
        if changed {
            assert_eq!(of_site, lists, "the new list");
        } else {
            assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
        }
    }
}

#[test]
fn a_plugin_started_again_ends_the_segment_only_when_it_lists_other_tools() {
    for changed in [true, false] {
        let w = installed(ApprovalMode::Never);
        add(&w, "git");
        if changed {
            // It had failed to start: started again, its backend lists its tool.
            w.plugins
                .tools_after_restart("git", vec![tool("git__status")]);
        }
        script(
            &w,
            &[("t1", "papote__restart_plugin", json!({ "plugin": "git" }))],
        );
        w.agent.script(says("Restarted.").to_vec());
        w.send("Restart git.");

        assert_eq!(w.plugins.restarts().len(), 1);
        let requests = w.agent.requests();
        assert_eq!(requests.len(), 1 + usize::from(changed));
        assert_eq!(reply_to(&w, "t1").is_none(), changed);
        let status = "git.status".to_owned();
        assert_eq!(listed(requests.last().unwrap()).contains(&status), changed);
    }
}

#[test]
fn a_permission_granted_at_once_changes_no_tool_and_ends_no_segment() {
    let w = installed(ApprovalMode::Never);
    add(&w, "app");
    let request = json!({ "plugin": "app", "item": "network:https://quay.io",
        "reason": "to pull an image" });
    script(&w, &[("t1", "papote__request_permission", request)]);
    w.send("Get ready to pull.");

    let (text, is_error) = reply_to(&w, "t1").unwrap();
    assert!(!is_error, "{text}");
    assert_eq!(w.agent.requests().len(), 1);
    assert_eq!(w.agent.killed.load(Ordering::SeqCst), 0);
}

/// `w` whose workspace has the folder `C:\dev` holding the agent file `name`, its header
/// ending with `tools` (a `tools:` line, or nothing for every tool).
fn with_agent(w: Cc, name: &str, tools: &str) -> Cc {
    let files = Arc::new(Files::default());
    files.0.lock().unwrap().push(file(
        &format!(".papote/agents/{name}.md"),
        &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
    ));
    with_folder(&w, "C:\\dev");
    w.with_engine(|e| e.with_agent_files(files))
}

#[test]
fn a_called_agent_that_adds_a_plugin_ends_its_callers_segment_too() {
    let w = with_agent(installed(ApprovalMode::Never), "helper", "");
    let task = json!({ "agent": "helper", "task": "Add the build plugin.", "mode": "nested" });
    script(&w, &[("t1", "papote__call_agent", task)]);
    // The called agent's own segments: the proposal ends the first.
    let propose = json!({ "id": "app", "reason": "To build the project." });
    script(&w, &[("n1", "papote__propose_plugin", propose)]);
    let mut added = vec![Do::Start("claude-ran")];
    added.extend(says("Added the build plugin."));
    w.agent.script(added);
    // The caller's second one.
    w.agent.script(says("It is added.").to_vec());
    w.send("Get the build plugin.");

    let requests = w.agent.requests();
    assert_eq!(requests.len(), 4, "two of the caller, two of the called");
    let build = "app.build".to_owned();
    assert!(!listed(&requests[0]).contains(&build));
    assert!(listed(&requests[3]).contains(&build), "the caller's list");
    assert_eq!(reply_to(&w, "t1"), None, "held");
    assert!(
        requests[3]
            .prompt
            .contains("- papote.call_agent (call t1): result: "),
        "{}",
        requests[3].prompt
    );
}

#[test]
fn a_tool_the_agents_file_withholds_is_not_listed_by_the_new_segment() {
    let narrow = "tools: [papote.propose_plugin, app.build]\n";
    let mut w = with_agent(installed(ApprovalMode::Never), "narrow", narrow);
    w.plugins
        .set_plugin_tools("app", vec![tool("app__build"), tool("app__deploy")]);
    let patch = ChoicePatch {
        agent: Some("narrow".into()),
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    w.conv = block_on(w.engine.create_conversation(Some(&dev()), &patch))
        .unwrap()
        .id;
    let propose = json!({ "id": "app", "reason": "To build the project." });
    script(&w, &[("t1", "papote__propose_plugin", propose)]);
    let mut second = step_of(&[("t2", "app__deploy", json!({}))]);
    second.remove(0);
    second.extend(says("Not mine to call."));
    w.agent.script(second);
    w.send("Build it.");

    let requests = w.agent.requests();
    assert_eq!(requests.len(), 2);
    let offered = listed(&requests[1]);
    assert!(offered.contains(&"app.build".to_owned()), "{offered:?}");
    assert!(!offered.contains(&"app.deploy".to_owned()), "{offered:?}");
    // Nor callable: the file is read at the call too.
    let (text, is_error) = reply_to(&w, "t2").unwrap();
    assert!(is_error, "{text}");
    assert!(w.plugins.calls().is_empty());
}
