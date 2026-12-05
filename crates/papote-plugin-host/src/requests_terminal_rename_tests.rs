//! `terminal.rename` on real shells: who may rename (close's rule), the 60-character bound,
//! the empty name that gives the automatic one back, and `list_sessions` showing the name.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::tests::{A, AGENT_A, AGENT_B, PERSON, Rig, refused, rig};
use super::*;
use papote_core::plugin::terminal::{TERMINAL_HOLD, TERMINAL_RENAME, TERMINAL_SHARE};

impl Rig {
    async fn rename(&self, from: u64, session: &Value, name: Value) -> Answer {
        let params = json!({ "session": session, "name": name });
        self.ask(from, TERMINAL_RENAME, params).await
    }

    /// The name `from` sees for its first listed session.
    async fn listed_name(&self, from: u64) -> Value {
        self.sessions(from, true).await[0]["name"].clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_renames_and_every_lister_sees_the_name() {
    let rig = rig(true);
    let id = rig.agent_create(AGENT_A, A, json!({})).await.unwrap()["session"].clone();

    let named = rig.rename(AGENT_A, &id, json!("  build  ")).await.unwrap();
    assert_eq!(named, json!({ "name": "build" }), "trimmed");
    assert_eq!(rig.listed_name(AGENT_A).await, "build");
    assert_eq!(rig.listed_name(AGENT_B).await, "build", "listed with all");
    assert_eq!(rig.listed_name(PERSON).await, "build");
    rig.close(PERSON, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn another_conversation_may_not_rename_even_when_shared() {
    let rig = rig(true);
    let id = rig.agent_create(AGENT_A, A, json!({})).await.unwrap()["session"].clone();

    refused(
        rig.rename(AGENT_B, &id, json!("mine")).await,
        REFUSED,
        "has not shared",
    );
    let share = json!({ "session": id, "share": "readWrite" });
    rig.ask(PERSON, TERMINAL_SHARE, share).await.unwrap();
    refused(
        rig.rename(AGENT_B, &id, json!("mine")).await,
        REFUSED,
        "may rename it",
    );
    assert_eq!(rig.listed_name(PERSON).await, Value::Null, "unchanged");
    rig.close(PERSON, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_renames_any_session_and_holds_off_the_owner() {
    let rig = rig(true);
    let id = rig.agent_create(AGENT_A, A, json!({})).await.unwrap()["session"].clone();

    let named = rig.rename(PERSON, &id, json!("tests")).await.unwrap();
    assert_eq!(named["name"], "tests");
    rig.ask(PERSON, TERMINAL_HOLD, json!({ "session": id }))
        .await
        .unwrap();
    refused(
        rig.rename(AGENT_A, &id, json!("x")).await,
        REFUSED,
        "taken over",
    );
    assert_eq!(rig.listed_name(AGENT_A).await, "tests");
    rig.close(PERSON, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_past_sixty_characters_is_refused_not_cut() {
    let rig = rig(true);
    let made = rig.ask(PERSON, TERMINAL_CREATE, json!({ "name": "dev" }));
    let id = made.await.unwrap()["session"].clone();

    // Characters, not bytes: 60 accented letters are 120 bytes and fit.
    let sixty = "é".repeat(60);
    let named = rig.rename(PERSON, &id, json!(format!(" {sixty} "))).await;
    assert_eq!(named.unwrap()["name"], sixty.as_str());
    refused(
        rig.rename(PERSON, &id, json!("x".repeat(61))).await,
        INVALID_PARAMS,
        "at most 60",
    );
    assert_eq!(rig.listed_name(PERSON).await, sixty.as_str(), "unchanged");
    rig.close(PERSON, &id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_blank_or_absent_name_gives_the_automatic_one_back() {
    let rig = rig(true);
    let made = rig.ask(PERSON, TERMINAL_CREATE, json!({ "name": "dev" }));
    let id = made.await.unwrap()["session"].clone();

    for cleared in [json!(""), json!("   "), Value::Null] {
        rig.rename(PERSON, &id, json!("again")).await.unwrap();
        let answer = rig.rename(PERSON, &id, cleared.clone()).await.unwrap();
        assert_eq!(answer, json!({ "name": null }), "{cleared}");
        assert_eq!(rig.listed_name(PERSON).await, Value::Null, "{cleared}");
    }
    rig.rename(PERSON, &id, json!("again")).await.unwrap();
    let absent = rig.ask(PERSON, TERMINAL_RENAME, json!({ "session": id }));
    assert_eq!(absent.await.unwrap()["name"], Value::Null);
    refused(
        rig.rename(PERSON, &json!("t_nope!"), json!("x")).await,
        INVALID_PARAMS,
        TERMINAL_RENAME,
    );
    rig.close(PERSON, &id).await.unwrap();
}
