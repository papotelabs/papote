use super::*;
use crate::card::{BudgetPausedData, QuestionData};
use crate::conversation::TurnParent;
use crate::ids::{RunId, ToolCallId, WorkspaceSlug};
use ConversationState::{Done, NeedsYou, Working, YourTurn};
use serde_json::json;

fn conv(n: u8, updated: i64, tags: &[&str]) -> Conversation {
    let id = format!("c_01JD3X9A2K00000000000000{n:02}");
    serde_json::from_value(json!({
        "id": id, "workspace": "dev", "title": format!("Chat {n}"),
        "tags": tags, "state": "your-turn", "agent": "assistant", "provider": "anthropic",
        "model": "m", "costMicros": 1_500, "createdAt": 10, "updatedAt": updated
    }))
    .unwrap_or_else(|e| panic!("{e}"))
}

fn turn(n: u8, status: TurnStatus, started: i64, cost: u64, nested: bool) -> Turn {
    let run = |n: u8| RunId::parse(&format!("r_01JD3X9A2K00000000000000{n:02}"));
    let run = |n| run(n).unwrap_or_else(|e| panic!("{e}"));
    Turn {
        id: run(n),
        conversation_id: conv(1, 0, &[]).id,
        status,
        steps: 3,
        step_allowance: 10,
        cost_micros: cost,
        cost_allowance_micros: 0,
        plan_micros: None,
        plan_mark: None,
        interrupted: false,
        started_at: Timestamp(started),
        ended_at: None,
        parent: nested.then(|| TurnParent {
            turn: run(1),
            tool_call: ToolCallId("toolu_1".into()),
            agent: "mockups.designer".into(),
            outside_session: None,
        }),
        handed_from: Vec::new(),
        unattended: false,
        pool: None,
    }
}

fn query(params: Value) -> ConversationQuery {
    ConversationQuery::parse(&params).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_params_are_checked_and_defaulted() {
    let q = query(Value::Null);
    assert_eq!(
        (q.states.len(), q.tag, q.since, q.limit),
        (0, None, None, 50)
    );
    let q = query(
        json!({ "states": ["needs-you", "working"], "tag": " PR Ready ",
        "since": 5, "limit": 200 }),
    );
    assert_eq!(q.states, [NeedsYou, Working]);
    assert_eq!(q.tag.as_deref(), Some("pr-ready"));
    assert_eq!(q.since, Some(Timestamp(5)));
    assert_eq!(query(json!({ "tag": "  " })).tag, None);
    for bad in [
        json!({ "limit": 0 }),
        json!({ "limit": 201 }),
        json!({ "states": ["asleep"] }),
        json!({ "workspace": "other" }),
        json!({ "since": "yesterday" }),
        json!([]),
    ] {
        let refused = ConversationQuery::parse(&bad);
        assert!(
            refused.as_ref().is_err_and(TagRefusal::is_invalid),
            "{bad}: {refused:?}"
        );
    }
}

#[test]
fn select_filters_by_state_tag_and_since_newest_activity_first() {
    let all = vec![
        (conv(1, 100, &["bug"]), YourTurn),
        (conv(2, 300, &["bug", "pr-ready"]), NeedsYou),
        (conv(3, 200, &["pr-ready"]), Working),
        (conv(4, 50, &[]), Done),
    ];
    let ids = |(rows, _): (Vec<(Conversation, ConversationState)>, usize)| -> Vec<String> {
        rows.into_iter().map(|(c, _)| c.title).collect()
    };
    assert_eq!(
        ids(select(all.clone(), &query(json!({})))),
        ["Chat 2", "Chat 3", "Chat 1", "Chat 4"]
    );
    let q = query(json!({ "states": ["working", "needs-you"] }));
    assert_eq!(ids(select(all.clone(), &q)), ["Chat 2", "Chat 3"]);
    assert_eq!(
        ids(select(all.clone(), &query(json!({ "tag": "Bug" })))),
        ["Chat 2", "Chat 1"]
    );
    assert_eq!(
        ids(select(all.clone(), &query(json!({ "since": 100 })))),
        ["Chat 2", "Chat 3", "Chat 1"]
    );
    let (rows, total) = select(all, &query(json!({ "limit": 1 })));
    assert_eq!((rows.len(), total), (1, 4), "total counts every match");
}

#[test]
fn the_turn_in_progress_counts_its_nested_runs_still_going() {
    let turns = vec![
        turn(1, TurnStatus::Completed, 10, 400, false),
        turn(2, TurnStatus::Running, 20, 1_000, false),
        turn(3, TurnStatus::Running, 25, 250, true),
        turn(4, TurnStatus::Completed, 22, 900, true),
    ];
    let now = turn_now(&turns).unwrap_or_else(|| panic!("a turn runs"));
    assert_eq!(now.status, TurnStatus::Running);
    assert_eq!(now.started_at, Timestamp(20));
    assert_eq!(now.cost_micros, 1_250);
    assert_eq!((now.steps, now.step_allowance), (3, 10));
    assert_eq!(turn_now(&turns[..1]), None);
}

#[test]
fn spend_lists_top_level_turns_since_oldest_first() {
    let turns = vec![
        turn(2, TurnStatus::Completed, 30, 700, false),
        turn(1, TurnStatus::Completed, 10, 400, false),
        turn(3, TurnStatus::Completed, 35, 300, true),
        turn(4, TurnStatus::Waiting, 40, 50, false),
    ];
    let spent = spend_since(&turns, Timestamp(20));
    let pairs: Vec<(i64, u64)> = spent
        .iter()
        .map(|s| (s.started_at.0, s.cost_micros))
        .collect();
    assert_eq!(pairs, [(30, 700), (40, 50)]);
}

#[test]
fn a_card_names_only_its_family() {
    let question = CardBody::Question(QuestionData { questions: vec![] });
    assert_eq!(WaitingOn::of(&question), WaitingOn::Question);
    let cap: BudgetPausedData =
        serde_json::from_value(json!({ "scope": "turn", "cap": "steps", "spent": 3, "limit": 3 }))
            .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(WaitingOn::of(&CardBody::BudgetPaused(cap)), WaitingOn::Cap);
    let plugin = CardBody::Plugin(crate::card::PluginCard {
        kind: "deploy".into(),
        data: json!({ "secret": "x" }),
    });
    assert_eq!(WaitingOn::of(&plugin), WaitingOn::Other);
    assert_eq!(
        serde_json::to_value(WaitingOn::Approval).ok(),
        Some(json!("approval"))
    );
}

#[test]
fn a_row_holds_the_headers_facts_and_no_content() {
    let mut c = conv(1, 100, &["bug"]);
    c.next_message = Some("the unsent task".into());
    c.workspace = Some(WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")));
    let listed = row(c, NeedsYou, None, Some(WaitingOn::Question), Some(vec![]));
    let wire = serde_json::to_value(&listed).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        wire,
        json!({ "id": "c_01JD3X9A2K0000000000000001", "title": "Chat 1", "state": "needs-you",
            "tags": ["bug"], "agent": "assistant", "createdAt": 10, "lastActiveAt": 100,
            "costMicros": 1_500, "planMicros": 0, "planCostMicros": 0,
            "waitingOn": "question", "spend": [] })
    );
}

#[test]
fn a_plan_turn_carries_its_percent_apart_from_its_dollars() {
    let mut on_plan = turn(1, TurnStatus::Running, 10, 2_000, false);
    on_plan.plan_micros = Some(5_000_000);
    let mut nested = turn(2, TurnStatus::Running, 20, 500, true);
    nested.plan_micros = Some(1_000_000);
    let turns = [on_plan, nested];
    let now = turn_now(&turns).unwrap_or_else(|| panic!("no turn in progress"));
    assert_eq!((now.cost_micros, now.plan_micros), (2_500, Some(6_000_000)));
    let spend = spend_since(&turns, Timestamp(0));
    assert_eq!(
        (spend[0].cost_micros, spend[0].plan_micros),
        (2_000, Some(5_000_000))
    );
    let wire = serde_json::to_value(&spend[0]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(wire["planMicros"], 5_000_000);

    // A turn on dollars leaves the field out, so the view shows dollars.
    let dollars = [turn(3, TurnStatus::Running, 30, 700, false)];
    let wire =
        serde_json::to_value(spend_since(&dollars, Timestamp(0))).unwrap_or_else(|e| panic!("{e}"));
    assert!(wire[0].get("planMicros").is_none(), "{wire}");

    // The conversation's row holds its session's totals.
    let mut c = conv(1, 100, &[]);
    c.outside_session = Some(Box::new(crate::outside::OutsideSession {
        provider: "claude-code".into(),
        session_id: "s".into(),
        model: None,
        synced: None,
        plan: None,
        plan_micros: 8_000_000,
        plan_cost_micros: 1_000,
        notice: None,
    }));
    let listed = row(c, NeedsYou, None, None, None);
    assert_eq!(
        (listed.plan_micros, listed.plan_cost_micros),
        (8_000_000, 1_000)
    );
}
