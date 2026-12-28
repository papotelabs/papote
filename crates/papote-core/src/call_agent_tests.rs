use super::*;

#[test]
fn the_prepared_notification_opens_the_conversation_on_one_clipped_line() {
    let data = prepared_notification("Agent writer", "Review\nmain.rs", "/w/dev?c=c1");
    assert_eq!(data.title, "Conversation prepared with Agent writer");
    assert_eq!(data.body.as_deref(), Some("Review main.rs"));
    assert_eq!(
        data.action,
        Some(NotifyAction::Link {
            label: "Open conversation".into(),
            link: "/w/dev?c=c1".into()
        })
    );
    let long = prepared_notification(&"a".repeat(500), &"b".repeat(BODY_MAX + 5), "/w/d?c=1");
    assert_eq!(long.title.chars().count(), TITLE_MAX);
    assert_eq!(long.body.unwrap().chars().count(), BODY_MAX);
}

#[test]
fn parse_needs_agent_task_and_mode() {
    let p = parse_call(&json!({ "agent": " reviewer ", "task": " Review it. ", "mode": "nested" }))
        .unwrap();
    assert_eq!(p.agent, "reviewer");
    assert_eq!(p.task, "Review it.");
    assert_eq!(p.mode, Mode::Nested);
    assert!(
        parse_call(&json!({ "agent": "r", "task": "t" })).is_err(),
        "no mode"
    );
    assert!(parse_call(&json!({ "agent": "r", "task": "  ", "mode": "new" })).is_err());
    assert!(parse_call(&json!({ "agent": "", "task": "t", "mode": "new" })).is_err());
    assert!(parse_call(&json!({ "agent": "r", "task": "t", "mode": "later" })).is_err());
    assert!(
        parse_call(&json!({ "agent": "r", "task": "t", "mode": "new", "review": true })).is_err()
    );
    let long = "x".repeat(TASK_MAX + 1);
    assert!(parse_call(&json!({ "agent": "r", "task": long, "mode": "new" })).is_err());
}

#[test]
fn the_callers_working_folder_is_asked_for_only_with_mode_new() {
    let call = |mode: &str, folder: Value| {
        parse_call(&json!({ "agent": "r", "task": "t", "mode": mode, "workingFolder": folder }))
    };
    let plan = call("new", json!("caller")).unwrap();
    assert_eq!(plan.working_folder, Some(WorkingFolderOf::Caller));
    assert_eq!(
        call("start", json!("caller")).unwrap().working_folder,
        Some(WorkingFolderOf::Caller)
    );
    let plain = parse_call(&json!({ "agent": "r", "task": "t", "mode": "new" })).unwrap();
    assert_eq!(
        plain.working_folder, None,
        "not asked: as any new conversation"
    );
    for mode in ["nested", "handoff"] {
        let refused = call(mode, json!("caller")).unwrap_err();
        assert!(
            refused.contains("`workingFolder` goes with mode `new` or `start` only"),
            "{mode}: {refused}"
        );
    }
    // Nothing but `caller`: no path, no flag.
    for bad in [
        json!("own"),
        json!(".papote/work/a"),
        json!(true),
        json!(""),
    ] {
        assert!(call("new", bad.clone()).is_err(), "{bad}");
    }
    // The schema offers what the parser takes.
    let schema = call_agent_schema();
    assert_eq!(
        schema["properties"]["workingFolder"]["enum"],
        json!(["caller"])
    );
    assert!(CALL_AGENT_DESCRIPTION.contains("`workingFolder: \"caller\"`"));
}

#[test]
fn the_result_says_where_a_conversation_sharing_the_callers_folder_works() {
    let shared = shared_folder_text(Some(".papote/work/a"));
    assert!(shared.contains("`.papote/work/a`") && shared.contains("cannot end it"));
    assert!(shared_folder_text(None).contains("works in the workspace folder"));
}

#[test]
fn the_card_says_what_runs_and_quotes_the_task() {
    let plan = CallPlan {
        agent: "mockups.designer".into(),
        task: "Draw the Files tab.\nIn ui kind.".into(),
        mode: Mode::Handoff,
        working_folder: None,
    };
    let data = confirmation(&plan);
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some(CALL_AGENT));
    assert_eq!(
        data.action,
        "Hand this conversation over to mockups.designer"
    );
    assert!(
        data.details
            .contains("> Draw the Files tab.\n> In ui kind."),
        "{}",
        data.details
    );
}

#[test]
fn the_agent_call_card_reads_as_a_line_and_round_trips() {
    let plan = CallPlan {
        agent: "reviewer".into(),
        task: "\nReview main.rs.\nLook at errors.".into(),
        mode: Mode::Nested,
        working_folder: None,
    };
    let run = RunId::parse("r_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
    let data = agent_call_data(&plan, run);
    assert_eq!(
        agent_call_fallback(&data),
        "Called reviewer: Review main.rs."
    );
    let long = AgentCallData {
        task: "x".repeat(500),
        ..data.clone()
    };
    assert_eq!(
        agent_call_fallback(&long).chars().count(),
        "Called reviewer: ".len() + FALLBACK_TASK_MAX
    );
    let json = serde_json::to_value(&data).unwrap();
    assert_eq!(
        json,
        json!({ "agent": "reviewer", "task": plan.task, "run": "r_01ARZ3NDEKTSV4RRFFQ69G5FAV" })
    );
    assert_eq!(serde_json::from_value::<AgentCallData>(json).unwrap(), data);
    let outcome = serde_json::to_value(AgentCallOutcome {
        outcome: AgentCallEnd::Interrupted,
    })
    .unwrap();
    assert_eq!(outcome, json!({ "outcome": "interrupted" }));
}

#[test]
fn results_lead_with_the_outcome() {
    assert_eq!(
        completed_text("r", Some(" Done. ")),
        "Outcome: completed\n\nDone."
    );
    assert!(completed_text("r", None).contains("ended without a message"));
    assert!(stopped_text("r").starts_with("Outcome: stopped"));
}
