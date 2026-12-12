//! Step 19 of the `terminal.*` family: the person's `terminal.create` with a custom profile
//! starts its program (a real `cmd` or `sh`, found on `PATH`), an agent's is refused, and each
//! bad field is `-32602` with nothing started.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::tests::{A, AGENT_A, PERSON, Rig, refused, rig};
use super::{INVALID_PARAMS, REFUSED};
use papote_core::plugin::terminal::{TERMINAL_CREATE, TERMINAL_READ};
use serde_json::{Value, json};
use std::time::Duration;

/// A custom profile running the machine's shell, by its bare name, to print `hi-` then the
/// profile's own variable `MY_VAR`, and end.
fn echo_profile() -> Value {
    let (program, args) = if cfg!(windows) {
        ("cmd", json!(["/c", "echo", "hi-%MY_VAR%"]))
    } else {
        ("sh", json!(["-c", "echo hi-$MY_VAR"]))
    };
    json!({ "id": "custom:echo", "name": "Echo", "program": program, "args": args,
        "env": { "MY_VAR": "from-env" }, "icon": "square-terminal" })
}

/// [`echo_profile`] with `field` set to `value`.
fn with(field: &str, value: Value) -> Value {
    let mut custom = echo_profile();
    custom[field] = value;
    custom
}

impl Rig {
    async fn create_custom(&self, from: u64, custom: Value) -> crate::requests::Answer {
        self.ask(from, TERMINAL_CREATE, json!({ "custom": custom }))
            .await
    }

    /// The person's read of `session` once it holds `words`, within 20 s.
    async fn read_until(&self, session: &Value, words: &str) -> String {
        for _ in 0..200 {
            let read = self.ask(PERSON, TERMINAL_READ, json!({ "session": session }));
            let text = read.await.unwrap()["text"].as_str().unwrap().to_owned();
            if text.contains(words) {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{words:?} never came");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_custom_profile_starts_its_program_with_its_environment() {
    let rig = rig(true);
    let made = rig.create_custom(PERSON, echo_profile()).await.unwrap();
    assert_eq!(made["profile"], "custom:echo");
    let id = made["session"].clone();
    rig.read_until(&id, "hi-from-env").await;

    let listed = rig.sessions(PERSON, false).await;
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0]["session"].clone(), listed[0]["profile"].clone()),
        (id, json!("custom:echo"))
    );
}

#[tokio::test]
async fn an_agents_custom_profile_is_refused_whatever_it_holds() {
    let rig = rig(true);
    for custom in [
        echo_profile(),
        with("program", json!("no-such-program-xyz")),
    ] {
        refused(
            rig.agent_create(AGENT_A, A, json!({ "custom": custom }))
                .await,
            REFUSED,
            "only the person starts a custom profile, from the Terminal tab",
        );
    }
    assert!(rig.sessions(PERSON, true).await.is_empty());
}

#[tokio::test]
async fn profile_and_custom_together_are_refused() {
    let rig = rig(true);
    let both = json!({ "profile": "sh", "custom": echo_profile() });
    refused(
        rig.ask(PERSON, TERMINAL_CREATE, both).await,
        INVALID_PARAMS,
        "give profile or custom, not both",
    );
    assert!(rig.sessions(PERSON, true).await.is_empty());
}

#[tokio::test]
async fn each_bad_field_is_invalid_params_and_starts_nothing() {
    let rig = rig(true);
    let many = |n: usize, item: Value| Value::Array(vec![item; n]);
    let env = |n: usize| {
        let map = (0..n).map(|i| (format!("V{i}"), json!("x"))).collect();
        Value::Object(map)
    };
    let cases = [
        (with("id", json!("echo")), "custom.id:"),
        (with("id", json!("custom:")), "custom.id:"),
        (with("id", json!("custom:a b")), "custom.id:"),
        (with("id", json!("custom:é")), "custom.id:"),
        (
            with("id", json!(format!("custom:{}", "a".repeat(74)))),
            "custom.id:",
        ),
        (with("name", json!("   ")), "custom.name:"),
        (with("name", json!("n".repeat(61))), "custom.name:"),
        (with("program", json!("")), "custom.program:"),
        (with("program", json!("cmd\0")), "custom.program:"),
        (
            with("program", json!("no-such-program-xyz")),
            "\"no-such-program-xyz\" was not found",
        ),
        (with("program", json!("bin/sh")), "was not found"),
        (with("args", many(65, json!("a"))), "custom.args:"),
        (
            with("args", json!(["ok", "a".repeat(4 * 1024 + 1)])),
            "custom.args[1]:",
        ),
        (with("args", json!(["a\0b"])), "custom.args[0]:"),
        (with("env", env(65)), "custom.env: at most 64"),
        (with("env", json!({ "1A": "x" })), "not a variable name"),
        (with("env", json!({ "A-B": "x" })), "not a variable name"),
        (with("env", json!({ "PAPOTE_X": "x" })), "are the core's"),
        (
            with("env", json!({ "papote_terminal_session": "x" })),
            "are the core's",
        ),
        (
            with("env", json!({ "BIG": "v".repeat(32 * 1024 + 1) })),
            "custom.env.BIG:",
        ),
        (with("env", json!({ "NUL": "a\0" })), "custom.env.NUL:"),
        (with("icon", json!("i".repeat(41))), "custom.icon:"),
        (with("icon", json!("Not Lucide")), "custom.icon:"),
        (with("extra", json!(1)), "unknown field `extra`"),
    ];
    for (custom, words) in cases {
        refused(
            rig.create_custom(PERSON, custom).await,
            INVALID_PARAMS,
            words,
        );
    }
    assert!(
        rig.sessions(PERSON, true).await.is_empty(),
        "nothing started"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limits_themselves_are_accepted() {
    let rig = rig(true);
    let mut custom = with("id", json!(format!("custom:{}", "a".repeat(73))));
    custom["name"] = json!("n".repeat(60));
    custom["icon"] = json!("i".repeat(40));
    let made = rig.create_custom(PERSON, custom).await.unwrap();
    assert_eq!(made["profile"].as_str().unwrap().len(), 80);
    rig.close(PERSON, &made["session"]).await.unwrap();
}
