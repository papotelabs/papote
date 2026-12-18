//! Edge cases of the core's domain, through its public API: ids and topics a client may send,
//! patches a shell applies, the LLM history built from a damaged record, and answers to a
//! question card that do not fit it (wiki: URL format, Ids and slugs; Backend design, Subscribe
//! per view; Agent protocol, When the backend restarts; Core tools and cards).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::ask::{check_answers, parse_ask};
use papote_core::card::QuestionAnswer;
use papote_core::history::{CUT_OFF, llm_history};
use papote_core::ids::{CardId, ConversationId, MessageId, RunId, ToolCallId, WorkspaceSlug};
use papote_core::message::{Block, Message, MessageStatus, Role};
use papote_core::path;
use papote_core::time::Timestamp;
use papote_core::view::{PatchOp, PathSeg, Topic, apply};
use serde_json::{Value, json};

const ULID: &str = "01JD3X9A2K0000000000000000";

#[test]
fn ids_refuse_lookalikes_and_padding() {
    for bad in [
        format!("c_{}", ULID.to_lowercase()),
        format!("c_{ULID}0"),
        format!("c_{}", &ULID[1..]),
        format!("c_{ULID}\u{0}"),
        format!(" c_{ULID}"),
        format!("c_{ULID}\n"),
        format!("C_{ULID}"),
        format!("c-{ULID}"),
        format!("c__{ULID}"),
        format!("c_{}", ULID.replace('0', "０")),
        format!("c_{}", ULID.replace('1', "\u{661}")),
        format!("c_{}U", &ULID[..25]),
        format!("c_../{}", &ULID[3..]),
        String::new(),
        "c_".into(),
    ] {
        assert!(ConversationId::parse(&bad).is_err(), "{bad:?}");
    }
    // Each prefix is its own type.
    let body = ULID;
    assert!(MessageId::parse(&format!("m_{body}")).is_ok());
    assert!(RunId::parse(&format!("m_{body}")).is_err());
    assert!(CardId::parse(&format!("c_{body}")).is_err());
    let from_json: Result<CardId, _> = serde_json::from_value(json!(5));
    assert!(from_json.is_err());
}

#[test]
fn slugs_hold_only_their_alphabet_and_length() {
    assert!(WorkspaceSlug::parse(&"a".repeat(64)).is_ok());
    for bad in [
        "a".repeat(65),
        "dév".into(),
        "a/b".into(),
        "..".into(),
        ".".into(),
        "a b".into(),
        "default\u{0}".into(),
        "default\n".into(),
        "con\\x".into(),
        "-lead".into(),
        "UPPER".into(),
        "é".repeat(20),
    ] {
        assert!(WorkspaceSlug::parse(&bad).is_err(), "{bad:?}");
    }
}

#[test]
fn topics_parse_whole_entity_paths_only() {
    let conv = format!("conversation/c_{ULID}");
    assert!(Topic::parse(&conv).is_ok());
    for bad in [
        format!("{conv}/"),
        format!("{conv}/messages"),
        format!("/{conv}"),
        format!("conversation//c_{ULID}"),
        "workspace/dev/plugins/".into(),
        "workspace/dev/plugins/plugins".into(),
        "workspace/dev//plugins".into(),
        "workspace/../dev".into(),
        "workspace/dev\u{0}".into(),
        "workspace".into(),
        "workspace/".into(),
        "Workspace/dev".into(),
        "".into(),
        "/".into(),
    ] {
        assert!(Topic::parse(&bad).is_err(), "{bad:?}");
    }
    // A workspace may be named `plugins`: its own topics stay distinct.
    let ws = Topic::parse("workspace/plugins").unwrap();
    let ps = Topic::parse("workspace/plugins/plugins").unwrap();
    assert_ne!(ws, ps);
    assert_eq!(ps.to_string(), "workspace/plugins/plugins");
}

#[test]
fn patches_that_do_not_fit_fail_without_panicking() {
    let base = json!({ "messages": { "m": { "blocks": [{ "text": "a" }] } }, "n": 1 });
    let bad = [
        PatchOp::Set {
            path: vec![],
            value: json!(1),
        },
        PatchOp::Append {
            path: vec![],
            text: "x".into(),
        },
        PatchOp::set(path!["messages", "m", "blocks", 5usize], &1),
        PatchOp::set(
            vec![
                PathSeg::Key("messages".into()),
                PathSeg::Key("m".into()),
                PathSeg::Key("blocks".into()),
                PathSeg::Index(u32::MAX),
            ],
            &1,
        ),
        PatchOp::set(path!["messages", "m", "blocks", "0"], &1),
        PatchOp::set(path!["n", "deeper"], &1),
        PatchOp::set(vec![PathSeg::Index(0)], &1),
        PatchOp::Append {
            path: path!["n"],
            text: "x".into(),
        },
        PatchOp::Append {
            path: path!["messages", "m", "blocks", 0usize, "missing"],
            text: "x".into(),
        },
        PatchOp::Append {
            path: path!["messages", "m", "blocks", 3usize, "text"],
            text: "x".into(),
        },
    ];
    for op in bad {
        let mut v = base.clone();
        assert!(apply(&mut v, &op).is_err(), "{op:?}");
    }
    // Text of any content appends as is.
    let mut v = base.clone();
    let text = "\u{0}\u{202e}🙂\r\n\"}";
    let op = PatchOp::Append {
        path: path!["messages", "m", "blocks", 0usize, "text"],
        text: text.into(),
    };
    apply(&mut v, &op).unwrap();
    assert_eq!(v["messages"]["m"]["blocks"][0]["text"], format!("a{text}"));
}

#[test]
fn ops_from_the_wire_are_only_set_and_append() {
    for raw in [
        json!({ "op": "delete", "path": ["a"] }),
        json!({ "op": "set", "path": ["a"] }),
        json!({ "op": "append", "path": ["a"] }),
        json!({ "op": "append", "path": "a", "text": "x" }),
        json!({ "op": "set", "path": [-1], "value": 1 }),
        json!({ "op": "set", "path": [1.5], "value": 1 }),
        json!({ "path": ["a"], "value": 1 }),
    ] {
        assert!(
            serde_json::from_value::<PatchOp>(raw.clone()).is_err(),
            "{raw}"
        );
    }
}

fn id(n: u8) -> String {
    format!("{n:026}")
}

fn msg(n: u8, role: Role, status: MessageStatus, blocks: Vec<Block>) -> Message {
    Message {
        id: MessageId::parse(&format!("m_{}", id(n))).unwrap(),
        conversation_id: ConversationId::parse(&format!("c_{}", id(0))).unwrap(),
        turn_id: RunId::parse(&format!("r_{}", id(0))).unwrap(),
        role,
        status,
        created_at: Timestamp(0),
        blocks,
        prompt_sources: None,
    }
}

fn text(t: &str) -> Block {
    Block::Text { text: t.into() }
}

fn call(c: &str) -> Block {
    Block::ToolCall {
        id: ToolCallId(c.into()),
        name: "demo.roll".into(),
        input: json!({}),
        started_at: None,
    }
}

fn result(c: &str, content: &str) -> Block {
    Block::ToolResult {
        tool_call_id: ToolCallId(c.into()),
        content: content.into(),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    }
}

/// Every call in the history has exactly one result, in the message right after it.
fn assert_paired(history: &[Message]) {
    for (i, m) in history.iter().enumerate() {
        let calls: Vec<&ToolCallId> = m.tool_calls().map(|(id, _, _)| id).collect();
        if calls.is_empty() {
            continue;
        }
        let next = history
            .get(i + 1)
            .expect("a result message follows the calls");
        assert_eq!(next.role, Role::Tool);
        for c in calls {
            let n = next
                .blocks
                .iter()
                .filter(
                    |b| matches!(b, Block::ToolResult { tool_call_id, .. } if tool_call_id == c),
                )
                .count();
            assert_eq!(n, 1, "{c:?} in {next:?}");
        }
    }
    for (i, m) in history.iter().enumerate() {
        if m.role == Role::Tool {
            assert!(
                i > 0 && history[i - 1].role == Role::Assistant,
                "orphan results at {i}"
            );
        }
    }
}

#[test]
fn a_damaged_record_still_gives_a_well_formed_history() {
    use MessageStatus::*;
    let messages = vec![
        // Results with no call before them (the record starts mid-way).
        msg(1, Role::Tool, Complete, vec![result("ghost", "boo")]),
        msg(2, Role::User, Complete, vec![text("Roll.")]),
        // Two calls, one result, and a result for a call never made.
        msg(3, Role::Assistant, Complete, vec![call("a"), call("b")]),
        msg(
            4,
            Role::Tool,
            Complete,
            vec![result("a", "6"), result("zzz", "x")],
        ),
        // A call whose results message was cut off mid-write.
        msg(
            5,
            Role::Assistant,
            Complete,
            vec![text("Again."), call("c")],
        ),
        msg(6, Role::Tool, Streaming, vec![result("c", "half")]),
        // An empty complete message and an interrupted answer: never sent.
        msg(7, Role::Assistant, Complete, vec![]),
        msg(8, Role::Assistant, Interrupted, vec![text("Partial")]),
        msg(9, Role::User, Complete, vec![text("Well?")]),
        // Calls back to back with no results at all.
        msg(10, Role::Assistant, Complete, vec![call("d")]),
        msg(11, Role::Assistant, Complete, vec![call("e")]),
    ];
    let history = llm_history(&messages, &[]);
    assert_paired(&history);
    let all = format!("{history:?}");
    for gone in ["ghost", "zzz", "half", "Partial"] {
        assert!(!all.contains(gone), "{gone} was sent: {all}");
    }
    assert_eq!(history[0].role, Role::User, "{history:?}");
    let cut: Vec<&ToolCallId> = history
        .iter()
        .flat_map(|m| &m.blocks)
        .filter_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error: true,
                ..
            } if content == CUT_OFF => Some(tool_call_id),
            _ => None,
        })
        .collect();
    let names: Vec<&str> = cut.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(names, ["b", "c", "d", "e"]);
    assert!(llm_history(&[], &[]).is_empty());
}

fn question(multi: bool) -> Value {
    json!({ "questions": [ { "question": "Which?", "header": "Pick", "multiSelect": multi,
        "options": [ { "label": "SQLite", "description": "file" }, { "label": "Postgres", "description": "server" } ] } ] })
}

fn answer(index: u32, selected: &[&str]) -> QuestionAnswer {
    QuestionAnswer {
        index,
        selected: selected.iter().map(|s| s.to_string()).collect(),
        other: None,
        notes: None,
        dismissed: false,
        attachments: vec![],
    }
}

#[test]
fn answers_that_do_not_fit_the_question_are_refused() {
    let single = parse_ask(&question(false)).unwrap();
    let multi = parse_ask(&question(true)).unwrap();
    assert!(check_answers(&single, &[answer(0, &["SQLite"])]).is_ok());
    assert!(check_answers(&multi, &[answer(0, &["SQLite", "Postgres"])]).is_ok());
    let bad: [(&papote_core::card::QuestionData, Vec<QuestionAnswer>); 7] = [
        (&single, vec![]),
        (
            &single,
            vec![answer(0, &["SQLite"]), answer(1, &["SQLite"])],
        ),
        (&single, vec![answer(1, &["SQLite"])]),
        (&single, vec![answer(0, &["sqlite"])]),
        (&single, vec![answer(0, &["SQLite", "Postgres"])]),
        (&single, vec![answer(0, &[])]),
        (&multi, vec![answer(0, &["SQLite", "MySQL"])]),
    ];
    for (data, answers) in bad {
        assert!(check_answers(data, &answers).is_err(), "{answers:?}");
    }
    let blank_other = QuestionAnswer {
        other: Some(" \t\n".into()),
        ..answer(0, &[])
    };
    assert!(check_answers(&single, &[blank_other]).is_err());
    let typed = QuestionAnswer {
        other: Some("MySQL".into()),
        ..answer(0, &[])
    };
    assert!(check_answers(&single, &[typed]).is_ok());
}

#[test]
fn ask_calls_outside_the_limits_are_refused() {
    let with = |edit: &dyn Fn(&mut Value)| {
        let mut v = question(false);
        edit(&mut v);
        parse_ask(&v)
    };
    // The header counts characters, not bytes.
    assert!(with(&|v| v["questions"][0]["header"] = json!("é".repeat(12))).is_ok());
    for edit in [
        &(|v: &mut Value| v["questions"][0]["header"] = json!("é".repeat(13)))
            as &dyn Fn(&mut Value),
        &|v| v["questions"][0]["header"] = json!(""),
        &|v| v["questions"][0]["question"] = json!(" \n "),
        &|v| v["questions"] = json!([]),
        &|v| v["questions"] = Value::Array(vec![v["questions"][0].clone(); 5]),
        &|v| v["questions"][0]["options"][1]["label"] = json!("SQLite"),
        &|v| v["questions"][0]["options"][1]["description"] = json!(""),
        &|v| v["questions"][0]["options"] = json!([v["questions"][0]["options"][0].clone()]),
        &|v| v["questions"][0]["multiSelect"] = json!("yes"),
        &|v| v["questions"][0]["extra"] = json!(1),
        &|v| *v = json!(null),
        &|v| *v = json!("Which?"),
    ] {
        assert!(with(edit).is_err());
    }
}
