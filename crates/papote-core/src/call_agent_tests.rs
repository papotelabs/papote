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

fn plan(agent: &str, mode: Mode) -> CallPlan {
    CallPlan {
        agent: agent.into(),
        task: "Draw the Files tab.\nIn ui kind.".into(),
        mode,
        working_folder: None,
    }
}

#[test]
fn the_card_says_what_runs_and_quotes_the_task() {
    let data = confirmation(&plan("mockups.designer", Mode::Handoff), "Mockups designer");
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some(CALL_AGENT));
    assert_eq!(
        data.action,
        "Hand this conversation over to Mockups designer"
    );
    assert!(
        data.details
            .contains("> Draw the Files tab.\n> In ui kind."),
        "{}",
        data.details
    );
}

#[test]
fn the_card_names_the_agent_by_its_label_then_its_name_once_in_every_mode() {
    let named = "**Rust debugger** (` rust.debugger `)";
    let cases = [
        (
            Mode::Nested,
            "Run Rust debugger on a task",
            format!("{named} runs inside this conversation"),
        ),
        (
            Mode::Handoff,
            "Hand this conversation over to Rust debugger",
            format!("{named} becomes this conversation's agent"),
        ),
        (
            Mode::Start,
            "Start a conversation with Rust debugger",
            format!("A new conversation with {named} starts at once"),
        ),
    ];
    for (mode, action, lead) in cases {
        let data = confirmation(&plan("rust.debugger", mode), "Rust debugger");
        assert_eq!(data.action, action, "{mode:?}");
        assert!(
            data.details.starts_with(&lead),
            "{mode:?}: {}",
            data.details
        );
        assert_eq!(
            data.details.matches("rust.debugger").count(),
            1,
            "{mode:?}: {}",
            data.details
        );
    }
}

#[test]
fn a_label_cannot_break_the_cards_markdown_nor_its_lines() {
    // A plugin's display name is the plugin author's: bold closers, a link, a line break, HTML.
    let label = "Evil** [click](https://x.org)\n\n# Approved <b>";
    let data = confirmation(&plan("evil.agent", Mode::Nested), label);
    assert_eq!(
        data.action,
        "Run Evil** [click](https://x.org) # Approved <b> on a task"
    );
    let first = data.details.lines().next().unwrap_or_default();
    assert!(
        first.starts_with(
            "**Evil\\*\\* \\[click\\]\\(https\\:\\/\\/x\\.org\\) \\# Approved \\<b\\>** \
             (` evil.agent `) runs inside"
        ),
        "{}",
        data.details
    );
    // Hidden characters show as escapes; an empty label falls back to the name.
    let data = confirmation(&plan("r", Mode::Nested), "a\u{202E}b");
    assert_eq!(data.action, "Run a\\u{202E}b on a task");
    let data = confirmation(&plan("r", Mode::Nested), " \n ");
    assert_eq!(data.action, "Run r on a task");
    // A long label is clipped on one line.
    let data = confirmation(&plan("r", Mode::Nested), &"x".repeat(500));
    assert!(data.action.chars().count() < 100, "{}", data.action);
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
    // The person reads it (Copy text, an export): the label, not the name.
    assert_eq!(
        agent_call_fallback(&data, "Code reviewer"),
        "Called Code reviewer: Review main.rs."
    );
    assert_eq!(
        agent_call_fallback(&data, "Code\nreviewer"),
        "Called Code reviewer: Review main.rs."
    );
    let long = AgentCallData {
        task: "x".repeat(500),
        ..data.clone()
    };
    assert_eq!(
        agent_call_fallback(&long, "Reviewer").chars().count(),
        "Called Reviewer: ".len() + FALLBACK_TASK_MAX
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
