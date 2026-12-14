//! Papote's own Settings agent in the engine: run on its shipped file (its body, its tier and
//! effort, its tools as its filter), reached by `papote.call_agent`, and replaced by the
//! workspace's override, which Customize first writes as the shipped file.

use super::World;
use super::agents::{start_with, tool, with_agents};
use super::confirm_notify::result_of;
use super::learn::setup;
use crate::agent_file::Tier;
use crate::agents::{SETTINGS_AGENT, SETTINGS_FILE, settings};
use crate::choice::{ApprovalMode, ChoicePatch, Effort};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::tiers::SavedTier;
use crate::tools::dotted_name;
use serde_json::json;

/// The workspace's override of the Settings agent.
const OVERRIDE: &str = ".papote/agents/overrides/papote.settings.md";

/// Maps the tier its file asks for, `balanced`, on the provider.
fn map_balanced(w: &World) {
    w.engine.provider_set().replace_saved_tiers(vec![SavedTier {
        provider: "fake".into(),
        tier: Tier::Balanced,
        model: "fake-small".into(),
    }]);
}

/// The layer 4 a step of the Settings agent ends with, as shipped.
fn shipped_instructions() -> String {
    format!("## Your own instructions\n{}", settings().body)
}

#[test]
fn a_run_of_it_gets_its_files_body_effort_and_tools() {
    let (mut w, _) = with_agents();
    map_balanced(&w);
    start_with(&mut w, SETTINGS_AGENT);
    let conv = w.conversation();
    assert_eq!(conv.agent, "papote.settings");
    assert_eq!(conv.model, "fake-small", "the tier its file names");
    assert_eq!(conv.effort, Some(Effort::Low), "the file's effort");

    w.plugins.set_tools(
        ["files__read", "files__write", "git__push"]
            .map(tool)
            .to_vec(),
    );
    w.provider.push_tool_call("t1", "files__write", json!({}));
    w.provider.push_text("Changed.");
    let run = w.send("Make the reviewer use the small model.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let request = w.provider.requests().pop().unwrap();
    assert!(
        request.system.ends_with(&shipped_instructions()),
        "{}",
        request.system
    );
    let offered: Vec<String> = request.tools.iter().map(|t| dotted_name(&t.name)).collect();
    // What its file names, and the three every conversation has.
    for name in settings().tools.iter().flatten() {
        assert!(offered.contains(name), "{name}: {offered:?}");
    }
    assert!(
        offered.contains(&"papote.confirm".to_owned()),
        "{offered:?}"
    );
    for name in [
        "files.read",
        "files.write",
        "git.push",
        "papote.call_agent",
        "papote.run_trimmed",
        "papote.request_permission",
        "papote.guide",
    ] {
        assert!(!offered.contains(&name.to_owned()), "{name}: {offered:?}");
    }
    // What its file does not name cannot be called either.
    assert!(w.plugins.calls().is_empty(), "never reached the plugin");
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error
            && text.starts_with("files.write exists but is not available to this conversation."),
        "{text}"
    );
}

#[test]
fn call_agent_hands_a_conversation_over_to_it() {
    let (mut w, _) = with_agents();
    map_balanced(&w);
    start_with(&mut w, "assistant");
    let never = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &never)).unwrap();
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        json!({ "agent": SETTINGS_AGENT, "task": "Raise the reviewer's effort.", "mode": "handoff" }),
    );
    w.provider.push_text("Reading the defaults.");
    w.send("More effort for the reviewer.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(text.contains("You are now papote.settings"), "{text}");
    let conv = w.conversation();
    assert_eq!(conv.agent, SETTINGS_AGENT);
    assert_eq!(conv.effort, Some(Effort::Low));
    let last = w.provider.requests().pop().unwrap();
    assert!(
        last.system.ends_with(&shipped_instructions()),
        "{}",
        last.system
    );
}

#[test]
fn customize_seeds_its_override_verbatim() {
    let (w, disk) = setup();
    let file = |path: &str| disk.0.lock().unwrap().get(path).cloned();
    let path = block_on(w.engine.agent_override(&w.slug, SETTINGS_AGENT)).unwrap();
    assert_eq!(path, OVERRIDE);
    assert_eq!(file(OVERRIDE).as_deref(), Some(SETTINGS_FILE));
    let seeded = block_on(w.engine.agents(&w.slug)).unwrap().remove(2);
    assert_eq!(seeded.entry.name, SETTINGS_AGENT);
    assert_eq!(seeded.entry.override_path.as_deref(), Some(OVERRIDE));
    assert_eq!(seeded.entry.override_problem, None);
    assert_eq!(seeded.instructions, settings().body);
    assert_eq!(
        seeded.filter(),
        crate::agent_file::settings_agent().filter()
    );
}
