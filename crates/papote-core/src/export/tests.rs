//! The exported document of a hand-built conversation: a nested agent call, a long tool
//! result, secret-looking values, and what is left out by construction.

use super::*;
use serde_json::json;

const CONV: &str = "c_00000000000000000000000001";
const TOP: &str = "r_00000000000000000000000001";
const NESTED: &str = "r_00000000000000000000000002";
const SESSION: &str = "5f1c2b9e-session-of-the-provider";
const KEY: &str = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";

fn id(prefix: &str, n: u32) -> String {
    format!("{prefix}_{n:026}")
}

fn conversation() -> Conversation {
    serde_json::from_value(json!({
        "id": CONV, "workspace": "dev", "title": "Fix the runner's restart!",
        "state": "your-turn", "agent": "assistant", "provider": "claude-code",
        "model": "default", "costMicros": 1200,
        "outsideSession": { "provider": "claude-code", "sessionId": SESSION },
        "nextMessage": "Thanks, merge it",
        "compactions": [{
            "upTo": id("m", 2), "by": "papote", "summary": format!("Key was {KEY}."),
            "model": "anthropic/claude-haiku", "tokensBefore": 1000, "costMicros": 10, "at": 5,
        }],
        "createdAt": 1, "updatedAt": 9,
    }))
    .unwrap()
}

fn turn(run: &str, started: i64, parent: Option<Value>) -> Turn {
    let mut t = json!({
        "id": run, "conversationId": CONV, "status": "completed", "steps": 1,
        "stepAllowance": 100, "costMicros": 600, "costAllowanceMicros": 5_000_000,
        "interrupted": false, "startedAt": started, "endedAt": started + 3,
    });
    if let Some(p) = parent {
        t["parent"] = p;
    }
    serde_json::from_value(t).unwrap()
}

fn message(n: u32, run: &str, role: &str, blocks: Value) -> Message {
    serde_json::from_value(json!({
        "id": id("m", n), "conversationId": CONV, "turnId": run, "role": role,
        "status": "complete", "createdAt": n, "blocks": blocks,
    }))
    .unwrap()
}

fn snapshot(long_result: &str) -> ConversationSnapshot {
    let messages = vec![
        message(
            1,
            TOP,
            "user",
            json!([{ "type": "text", "text": format!("Use {KEY} please") }]),
        ),
        message(
            2,
            TOP,
            "assistant",
            json!([
                { "type": "thinking", "text": "Plan.", "signature": "sig-opaque" },
                { "type": "redactedThinking", "data": "encrypted-blob" },
                { "type": "toolCall", "id": "toolu_1", "name": "papote.call_agent",
                  "input": { "agent": "reviewer", "task": "Review it", "mode": "nested" } },
            ]),
        ),
        message(
            3,
            NESTED,
            "user",
            json!([{ "type": "text", "text": "Review it" }]),
        ),
        message(
            4,
            NESTED,
            "assistant",
            json!([
                { "type": "toolCall", "id": "toolu_2", "name": "papote.run_trimmed",
                  "input": { "argv": ["cargo", "test"], "env": { "GITHUB_TOKEN": "ghp_x" },
                             "apiKey": "plain-value", "options": { "dbPassword": "hunter2" },
                             "secret": "secret:git/token", "maxTokens": 5 } },
            ]),
        ),
        message(
            5,
            NESTED,
            "tool",
            json!([
                { "type": "toolResult", "toolCallId": "toolu_2", "content": long_result,
                  "isError": false },
            ]),
        ),
        message(
            6,
            NESTED,
            "assistant",
            json!([{ "type": "text", "text": "Looks good." }]),
        ),
        message(
            7,
            TOP,
            "tool",
            json!([
                { "type": "toolResult", "toolCallId": "toolu_1", "content": "Looks good.",
                  "isError": false },
            ]),
        ),
    ];
    let card: Card = serde_json::from_value(json!({
        "id": id("k", 1), "conversationId": CONV, "owner": "papote", "toolCallId": "toolu_1",
        "turnId": TOP, "createdAt": 2, "settledAt": 7, "kind": "agent-call",
        "data": { "agent": "reviewer", "task": "Review it", "run": NESTED },
        "fallback": "Called reviewer", "status": null, "outcome": { "outcome": "completed" },
    }))
    .unwrap();
    let parent = json!({
        "turn": TOP, "toolCall": "toolu_1", "agent": "reviewer",
        "outsideSession": { "provider": "claude-code", "sessionId": "nested-session-id" },
    });
    ConversationSnapshot {
        conversation: conversation(),
        messages: messages.into_iter().map(|m| (m.id.clone(), m)).collect(),
        cards: [(card.id.clone(), card)].into_iter().collect(),
        turns: [turn(TOP, 1, None), turn(NESTED, 3, Some(parent))]
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect(),
        feedback: Default::default(),
    }
}

fn export(long_result: &str) -> Value {
    serde_json::to_value(document(snapshot(long_result), Timestamp(42), "0.9.0")).unwrap()
}

#[test]
fn the_document_is_versioned_and_keeps_the_header() {
    let doc = export("ok");
    assert_eq!(doc["format"], "papote-conversation");
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["papoteVersion"], "0.9.0");
    assert_eq!(doc["exportedAt"], 42);
    let c = &doc["conversation"];
    assert_eq!(c["title"], "Fix the runner's restart!");
    assert_eq!(
        (&c["provider"], &c["model"]),
        (&json!("claude-code"), &json!("default"))
    );
    assert_eq!((&c["createdAt"], &c["updatedAt"]), (&json!(1), &json!(9)));
    assert_eq!(doc["agents"], json!(["assistant", "reviewer"]));
    assert!(doc.get("unattached").is_none());
}

#[test]
fn a_nested_call_is_a_turn_of_its_own_linked_to_its_caller() {
    let doc = export("ok");
    let turns = doc["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0]["id"], TOP);
    assert!(turns[0].get("parent").is_none());
    let ids = |t: &Value| -> Vec<Value> {
        t["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].clone())
            .collect()
    };
    assert_eq!(
        ids(&turns[0]),
        [id("m", 1), id("m", 2), id("m", 7)].map(Value::from)
    );
    assert_eq!(turns[0]["cards"][0]["kind"], "agent-call");
    assert_eq!(turns[0]["cards"][0]["data"]["run"], NESTED);
    assert_eq!(
        turns[0]["cards"][0]["outcome"],
        json!({ "outcome": "completed" })
    );
    assert_eq!(turns[1]["id"], NESTED);
    assert_eq!(
        turns[1]["parent"],
        json!({ "turn": TOP, "toolCall": "toolu_1", "agent": "reviewer" })
    );
    assert_eq!(
        ids(&turns[1]),
        [3, 4, 5, 6].map(|n| Value::from(id("m", n)))
    );
}

#[test]
fn a_long_tool_result_keeps_its_start_and_end_around_a_marker() {
    let long = format!(
        "{}{}{}",
        "a".repeat(9_000),
        "b".repeat(5_000),
        "c".repeat(2_000)
    );
    let doc = export(&long);
    let content = doc["turns"][1]["messages"][2]["blocks"][0]["content"]
        .as_str()
        .unwrap();
    assert!(content.starts_with(&"a".repeat(8_000)));
    assert!(content.ends_with(&"c".repeat(2_000)));
    assert!(content.contains("[… 6000 characters cut by the export …]"));
    assert!(content.chars().count() < RESULT_MAX_CHARS + 100);
    // A short one is whole.
    assert_eq!(
        export("ok")["turns"][1]["messages"][2]["blocks"][0]["content"],
        "ok"
    );
}

#[test]
fn secret_looking_values_are_not_exported() {
    let doc = export("ok");
    let text = doc.to_string();
    for leaked in [
        SESSION,
        "nested-session-id",
        KEY,
        "ghp_x",
        "plain-value",
        "hunter2",
    ] {
        assert!(!text.contains(leaked), "{leaked} leaked");
    }
    for gone in ["sig-opaque", "encrypted-blob", "Thanks, merge it"] {
        assert!(!text.contains(gone), "{gone} exported");
    }
    let input = &doc["turns"][1]["messages"][1]["blocks"][0]["input"];
    assert_eq!(input["env"], json!({ "GITHUB_TOKEN": REDACTED }));
    assert_eq!(input["apiKey"], REDACTED);
    assert_eq!(input["options"]["dbPassword"], REDACTED);
    // A reference names a secret without holding it; a count is no secret.
    assert_eq!(input["secret"], "secret:git/token");
    assert_eq!(input["maxTokens"], 5);
    assert_eq!(input["argv"], json!(["cargo", "test"]));
    assert_eq!(
        doc["turns"][0]["messages"][0]["blocks"][0]["text"],
        format!("Use {REDACTED} please")
    );
    assert_eq!(
        doc["conversation"]["compactions"][0]["summary"],
        format!("Key was {REDACTED}.")
    );
    // The thinking is kept, without its signature; the encrypted block is left out.
    let blocks = doc["turns"][0]["messages"][1]["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0], json!({ "type": "thinking", "text": "Plan." }));
}

#[test]
fn token_shaped_text_is_scrubbed_and_ordinary_text_kept() {
    let cases = [
        ("Bearer abcdefghijklmnopqrstuv", "Bearer [redacted]"),
        (
            "curl -H 'Authorization: Basic dXNlcjpwYXNz'",
            "curl -H 'Authorization: [redacted]",
        ),
        (
            "DATABASE_URL=postgres://app/main?password=hunter2 token=abc",
            "DATABASE_URL=postgres://app/main?password=[redacted] token=[redacted]",
        ),
        (
            "commit 0123456789abcdef0123456789abcdef01234567",
            "commit 0123456789abcdef0123456789abcdef01234567",
        ),
        ("AKIAABCDEFGHIJKLMNOP1 here", "[redacted] here"),
        (
            "pip install sk-learn-something-else-long",
            "pip install sk-learn-something-else-long",
        ),
        ("task-sk-ant-api03-abcdefghijklmnopq123", "task-[redacted]"),
        ("desk-0123456789abcdefghijk", "desk-0123456789abcdefghijk"),
        ("Bearer short", "Bearer short"),
        (
            "café ghp_abcdefghijklmnopqrstuvwxyz0123456789!",
            "café [redacted]!",
        ),
    ];
    for (text, want) in cases {
        assert_eq!(redact::scrub_text(text), want, "{text}");
    }
}

#[test]
fn a_file_block_has_its_name_and_path_scrubbed() {
    let mut snap = snapshot("ok");
    let file = message(
        9,
        TOP,
        "user",
        json!([{
            "type": "file", "attachment": id("a", 1),
            "name": "ghp_abcdefghijklmnopqrstuvwxyz0123456789.txt",
            "path": format!(".papote/attachments/{CONV}/ghp_abcdefghijklmnopqrstuvwxyz0123456789.txt"),
            "size": 3,
        }]),
    );
    snap.messages.insert(file.id.clone(), file);
    let doc = serde_json::to_string(&document(snap, Timestamp(42), "0.9.0")).unwrap();
    assert!(!doc.contains("ghp_abcdefghijklmnop"), "{doc}");
    assert!(doc.contains("[redacted].txt"));
}

#[test]
fn messages_of_an_unknown_turn_are_kept_apart() {
    let mut snap = snapshot("ok");
    snap.turns.retain(|id, _| id.as_str() == TOP);
    let doc = serde_json::to_value(document(snap, Timestamp(42), "0.9.0")).unwrap();
    assert_eq!(doc["turns"].as_array().unwrap().len(), 1);
    assert_eq!(doc["unattached"]["messages"].as_array().unwrap().len(), 4);
    assert_eq!(doc["agents"], json!(["assistant"]));
}

#[test]
fn the_suggested_file_name_slugifies_the_title() {
    assert_eq!(
        suggested_file_name("Fix the runner's restart!"),
        "fix-the-runner-s-restart.papote-conversation.json"
    );
    assert_eq!(
        suggested_file_name("  Café / Étude  "),
        "café-étude.papote-conversation.json"
    );
    assert_eq!(
        suggested_file_name("!!"),
        "conversation.papote-conversation.json"
    );
    let long = suggested_file_name(&"word ".repeat(40));
    assert_eq!(long.len(), 59 + FILE_SUFFIX.len());
}
