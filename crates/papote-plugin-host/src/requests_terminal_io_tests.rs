//! Step 8 of the `terminal.*` family on real shells: write (text, keys, wait), read (cursor,
//! tail, caps, screen, notes), resize, and the person's share, hold and release, for the owner
//! agent, another conversation at each share level, and the person.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::tests::{A, AGENT_A, AGENT_B, PERSON, Rig, refused, rig};
use super::*;
use crate::requests_terminal_io::{ALTERNATE_NOTE, WINDOWS_NOTE, stream_note};
use papote_core::plugin::terminal::{
    TERMINAL_HOLD, TERMINAL_READ, TERMINAL_RELEASE, TERMINAL_RESIZE, TERMINAL_SHARE, TERMINAL_WRITE,
};

/// A command printing `lines` numbered lines `line1`… in the rig's shell.
fn count_to(lines: u32) -> String {
    if cfg!(windows) {
        format!("for /L %i in (1,1,{lines}) do @echo line%i")
    } else {
        format!("i=1; while [ $i -le {lines} ]; do echo line$i; i=$((i+1)); done")
    }
}

impl Rig {
    async fn agent_session(&self) -> Value {
        self.agent_create(AGENT_A, A, json!({})).await.unwrap()["session"].clone()
    }

    async fn write(&self, from: u64, session: &Value, extra: Value) -> Answer {
        let mut params = json!({ "session": session });
        params
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        self.ask(from, TERMINAL_WRITE, params).await
    }

    async fn run(&self, from: u64, session: &Value, text: &str, until: &str) -> Value {
        let wait = json!({ "text": text, "enter": true,
            "wait": { "until": until, "timeoutS": 20 } });
        let answer = self.write(from, session, wait).await.unwrap();
        assert_eq!(answer["reason"], "matched", "{answer}");
        answer
    }

    async fn read(&self, from: u64, session: &Value, extra: Value) -> Answer {
        let mut params = json!({ "session": session });
        params
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        self.ask(from, TERMINAL_READ, params).await
    }

    async fn share(&self, from: u64, session: &Value, share: &str) -> Answer {
        let params = json!({ "session": session, "share": share });
        self.ask(from, TERMINAL_SHARE, params).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_writes_and_waits_for_a_match_after_the_echo() {
    let rig = rig(true);
    let id = rig.agent_session().await;
    let answer = rig.run(AGENT_A, &id, "echo hello", "hello").await;
    assert!(
        answer["text"].as_str().unwrap().contains("hello"),
        "{answer}"
    );
    assert_eq!(answer["state"], "running");
    assert!(answer["cursor"].as_u64().unwrap() >= answer["from"].as_u64().unwrap());
    assert!(answer["header"].as_str().unwrap().contains("untrusted"));
    assert_eq!(answer.get("note").is_some(), cfg!(windows), "{answer}");

    let sent = rig
        .write(AGENT_A, &id, json!({ "keys": ["C-c"] }))
        .await
        .unwrap();
    assert_eq!(sent["reason"], "sent");
    assert!(
        sent["cursor"].is_u64() && sent.get("text").is_none(),
        "{sent}"
    );

    let quiet = json!({ "text": "echo still", "enter": true, "wait": { "quietMs": 300 } });
    let quiet = rig.write(AGENT_A, &id, quiet).await.unwrap();
    assert_eq!(quiet["reason"], "quiet", "{quiet}");
    let never = json!({ "text": "echo x", "enter": true,
        "wait": { "until": "zz-never-zz", "timeoutS": 1 } });
    let never = rig.write(AGENT_A, &id, never).await.unwrap();
    assert_eq!(never["reason"], "timeout", "{never}");
    rig.close(AGENT_A, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_write_is_refused_before_anything_is_typed() {
    let rig = rig(true);
    let id = rig.agent_session().await;
    for (extra, words) in [
        (json!({}), "give text, keys or enter"),
        (json!({ "keys": ["Ctrl+C"] }), "unknown key"),
        (json!({ "text": "x".repeat(70_000) }), "64 KiB"),
        (json!({ "text": "a", "wait": { "quietMs": 10 } }), "quietMs"),
        (
            json!({ "text": "a", "wait": { "timeoutS": 500 } }),
            "timeoutS",
        ),
        (
            json!({ "text": "a", "wait": { "until": "(?=x)" } }),
            "until",
        ),
        (json!({ "text": "a", "owner": "person" }), "unknown field"),
        // A write answers no read of its own: `wait` is how its output comes back.
        (json!({ "text": "a", "read": {} }), "unknown field `read`"),
    ] {
        refused(rig.write(AGENT_A, &id, extra).await, INVALID_PARAMS, words);
    }
    let bad = json!({ "session": "t_nope", "text": "a" });
    refused(
        rig.ask(AGENT_A, TERMINAL_WRITE, bad).await,
        INVALID_PARAMS,
        "",
    );
    rig.close(AGENT_A, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_are_capped_and_continue_from_their_cursor() {
    let rig = rig(true);
    *rig.settings.lock().unwrap() = json!({ "agentReadLines": 50 });
    let id = rig.agent_session().await;
    let start = rig.read(AGENT_A, &id, json!({})).await.unwrap()["cursor"].clone();
    rig.run(AGENT_A, &id, &count_to(300), "line300").await;

    let head = rig
        .read(AGENT_A, &id, json!({ "cursor": start }))
        .await
        .unwrap();
    assert_eq!(head["more"], true, "{head}");
    assert!(
        head["header"]
            .as_str()
            .unwrap()
            .contains("later lines omitted")
    );
    let next = head["cursor"].as_u64().unwrap();
    assert!(next > start.as_u64().unwrap());
    let rest = rig
        .read(AGENT_A, &id, json!({ "cursor": next }))
        .await
        .unwrap();
    assert_eq!(
        rest["from"].as_u64(),
        Some(next),
        "continues where the head stopped"
    );

    let tail = rig
        .read(AGENT_A, &id, json!({ "lines": 10 }))
        .await
        .unwrap();
    let text = tail["text"].as_str().unwrap();
    assert!(
        text.contains("line300") && !text.contains("line250"),
        "{text}"
    );
    assert!(tail.get("more").is_none());
    let header = tail["header"].as_str().unwrap();
    assert!(!header.contains("omitted"), "ten lines fit: {header}");

    let small = rig
        .read(AGENT_A, &id, json!({ "maxChars": 40 }))
        .await
        .unwrap();
    assert!(
        small["text"].as_str().unwrap().chars().count() <= 40,
        "{small}"
    );
    let header = small["header"].as_str().unwrap();
    assert!(header.contains("earlier lines omitted"), "{header}");

    let screen = rig
        .read(AGENT_A, &id, json!({ "screen": true }))
        .await
        .unwrap();
    assert!(screen["screen"]["cursorRow"].is_u64(), "{screen}");
    assert!(
        screen["text"].as_str().unwrap().contains("line"),
        "{screen}"
    );
    assert!(screen.get("note").is_none());
    for (bad, words) in [
        (
            json!({ "screen": true, "cursor": 0 }),
            "screen takes no cursor",
        ),
        (json!({ "cursor": 0, "lines": 3 }), "not both"),
        (json!({ "lines": 0 }), "at least 1"),
        (json!({ "stripped": true }), "unknown field `stripped`"),
        (json!({ "stripped": false }), "unknown field `stripped`"),
    ] {
        refused(rig.read(AGENT_A, &id, bad).await, INVALID_PARAMS, words);
    }
    rig.close(AGENT_A, &id).await.unwrap();
}

#[test]
fn every_windows_read_carries_the_screen_note_and_unix_only_in_the_alternate_screen() {
    assert_eq!(stream_note(true, false), Some(WINDOWS_NOTE));
    assert_eq!(stream_note(true, true), Some(WINDOWS_NOTE));
    assert_eq!(stream_note(false, true), Some(ALTERNATE_NOTE));
    assert_eq!(stream_note(false, false), None);
    assert!(WINDOWS_NOTE.contains("screen: true"));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_conversation_gets_what_the_person_shared() {
    let rig = rig(true);
    let id = rig.agent_session().await;
    let size = json!({ "session": id, "cols": 100, "rows": 30 });
    let write = json!({ "text": "echo b", "enter": true });

    refused(
        rig.read(AGENT_B, &id, json!({})).await,
        REFUSED,
        "has not shared",
    );
    refused(
        rig.write(AGENT_B, &id, write.clone()).await,
        REFUSED,
        "has not shared",
    );
    refused(
        rig.share(AGENT_A, &id, "readWrite").await,
        REFUSED,
        "only the person",
    );

    assert_eq!(
        rig.share(PERSON, &id, "read").await.unwrap()["share"],
        "read"
    );
    assert!(rig.read(AGENT_B, &id, json!({})).await.is_ok());
    refused(
        rig.write(AGENT_B, &id, write.clone()).await,
        REFUSED,
        "reading only",
    );
    let resize = rig.ask(AGENT_B, TERMINAL_RESIZE, size.clone());
    refused(resize.await, REFUSED, "reading only");

    rig.share(PERSON, &id, "readWrite").await.unwrap();
    assert_eq!(
        rig.write(AGENT_B, &id, write).await.unwrap()["reason"],
        "sent"
    );
    let resized = rig.ask(AGENT_B, TERMINAL_RESIZE, size).await.unwrap();
    assert_eq!(resized, json!({ "cols": 100, "rows": 30 }));
    refused(
        rig.close(AGENT_B, &id).await,
        REFUSED,
        "only the conversation",
    );
    refused(
        rig.share(PERSON, &id, "all").await,
        INVALID_PARAMS,
        "unknown variant",
    );

    let tiny = json!({ "session": id, "cols": 10, "rows": 30 });
    refused(
        rig.ask(AGENT_A, TERMINAL_RESIZE, tiny).await,
        INVALID_PARAMS,
        "columns",
    );
    rig.close(AGENT_A, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_hold_stops_agents_until_released_and_ends_with_the_views() {
    let rig = rig(true);
    let id = rig.agent_session().await;
    let on = json!({ "session": id });
    let write = json!({ "text": "echo a", "enter": true });

    refused(
        rig.ask(AGENT_A, TERMINAL_HOLD, on.clone()).await,
        REFUSED,
        "only the person",
    );
    assert_eq!(
        rig.ask(PERSON, TERMINAL_HOLD, on.clone()).await.unwrap()["held"],
        true
    );
    refused(
        rig.write(AGENT_A, &id, write.clone()).await,
        REFUSED,
        "taken over",
    );
    refused(rig.close(AGENT_A, &id).await, REFUSED, "taken over");
    let read = rig.read(AGENT_A, &id, json!({})).await.unwrap();
    assert_eq!(read["held"], true, "reading still works");
    assert!(
        rig.write(PERSON, &id, write.clone()).await.is_ok(),
        "the person types"
    );
    refused(
        rig.ask(AGENT_A, TERMINAL_RELEASE, on.clone()).await,
        REFUSED,
        "only the person",
    );

    let released = rig.ask(PERSON, TERMINAL_RELEASE, on.clone()).await.unwrap();
    assert_eq!(released["held"], false);
    assert!(rig.write(AGENT_A, &id, write.clone()).await.is_ok());

    // The plugin's last view closing gives it back too.
    rig.ask(PERSON, TERMINAL_HOLD, on).await.unwrap();
    refused(
        rig.write(AGENT_A, &id, write.clone()).await,
        REFUSED,
        "taken over",
    );
    rig.terminals
        .release_holds(&rig.access.ws, &rig.access.plugin);
    assert!(rig.write(AGENT_A, &id, write).await.is_ok());
    rig.close(AGENT_A, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_typing_is_told_once_to_each_conversation() {
    let rig = rig(true);
    let id = rig.agent_session().await;
    rig.share(PERSON, &id, "read").await.unwrap();
    let first = rig.read(AGENT_A, &id, json!({})).await.unwrap();
    assert!(first.get("personTyped").is_none(), "{first}");

    let typed = json!({ "text": "echo mine", "enter": true });
    rig.write(PERSON, &id, typed).await.unwrap();
    let person = rig.read(PERSON, &id, json!({})).await.unwrap();
    assert!(person.get("personTyped").is_none(), "never to the person");
    let told = rig.read(AGENT_A, &id, json!({})).await.unwrap();
    assert_eq!(told["personTyped"], true);
    let again = rig.read(AGENT_A, &id, json!({})).await.unwrap();
    assert!(again.get("personTyped").is_none(), "once");
    let other = rig.read(AGENT_B, &id, json!({})).await.unwrap();
    assert_eq!(other["personTyped"], true, "each conversation is told");
    rig.close(AGENT_A, &id).await.unwrap();
}
