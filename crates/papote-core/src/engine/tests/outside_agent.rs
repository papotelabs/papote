//! The agent a segment is run by, as the engine names it to an outside agent
//! ([`crate::outside::SegmentRequest::agent`]): the conversation's, and for a nested run the
//! called agent, whose session is its own.

use super::agents::{Files, file};
use super::call_agent::call;
use super::outside::cc;
use super::outside_fake::Do;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::fakes::block_on;
use crate::store::{ChangeSet, Store};
use std::sync::Arc;

#[test]
fn a_segment_names_the_agent_that_runs_it_the_called_one_for_a_nested_run() {
    let files = Arc::new(Files::default());
    files.0.lock().unwrap().push(file(
        ".papote/agents/helper.md",
        "---\nname: helper\ndescription: Helps.\n---\nHelp the agent that calls you.",
    ));
    let w = cc().with_engine(|engine| engine.with_agent_files(files));
    let slug = w.conversation().workspace.unwrap();
    let mut ws = block_on(w.store.workspace(&slug)).unwrap().unwrap();
    ws.folder = Some("C:\\dev".into());
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();
    let never_ask = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &never_ask)).unwrap();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call(
            "c1",
            "papote__call_agent",
            call("helper", "Go on.", "nested"),
        ),
        Do::EndStep,
        Do::Ask("c1"),
        Do::Step,
        Do::Text("Back."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Done."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Go deep.");

    let requests = w.agent.requests();
    let agents: Vec<&str> = requests.iter().map(|r| r.agent.as_str()).collect();
    assert_eq!(
        agents,
        ["assistant", "helper"],
        "the caller, then the called"
    );
    assert_eq!(
        w.agent.replies().len(),
        1,
        "the nested run answered its call"
    );
}
