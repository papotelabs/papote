//! A native (power) plugin asks the person itself (`confirm.ask`) while it serves a
//! conversation's tool call: the host puts the question on the engine's desk for that
//! conversation, holds the call's clock while it waits, gives the plugin the person's answer,
//! refuses any message but a conversation's tool call and a second ask of the same call, and
//! answers `declined` / `stopped` when the engine lets the question go (a Stop). The engine's
//! side is this test, pumping the desk as a turn does. Node must be on the PATH: the plugin is
//! the `confirm/gatekeeper` fixture.

use papote_core::fakes::RecordingSink;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::confirm_ask::{
    CANCELLED, ConfirmAskAnswer, ConfirmAskDecision, ConfirmDesk, STOPPED,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::{ConversationRef, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const A: &str = "c_01JD3X9A2K0000000000000000";

struct World {
    host: Host,
    desk: Arc<ConfirmDesk>,
    activity: Arc<RecordingSink>,
    work: PathBuf,
    _dir: tempfile::TempDir,
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn gatekeeper() -> PluginId {
    PluginId::parse("gatekeeper").unwrap()
}

fn conv() -> ConversationId {
    ConversationId::parse(A).unwrap()
}

/// A world whose tool calls may take `tool` of time not held.
fn world(tool: Duration) -> World {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/confirm");
    let (catalog, warnings) = Catalog::load(&[fixtures]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: dir.path().join("app"),
        home: None,
        proxy: None,
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let activity = Arc::new(RecordingSink::default());
    let timeouts = Timeouts {
        tool,
        ..Timeouts::default()
    };
    let host = Host::with_sandbox(
        catalog,
        activity.clone(),
        "0.0.0-test",
        timeouts,
        Some(sandbox),
    );
    let desk = Arc::new(ConfirmDesk::default());
    host.set_confirm_desk(desk.clone());
    let grants: Vec<PluginGrant> = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    World {
        host,
        desk,
        activity,
        work,
        _dir: dir,
    }
}

fn ask() -> Value {
    json!({ "action": "Deploy main to production", "target": "acme/site",
        "details": "Runs `deploy.yml` on `main`.", "typeToConfirm": "production" })
}

impl World {
    /// The `deploy` tool with `args`, called by conversation A: the plugin's answer.
    async fn call(&self, args: Value) -> Value {
        let caller = ConversationRef {
            id: &conv(),
            title: "Ship it",
        };
        let (ws, plugin) = (ws(), gatekeeper());
        let outcome = self
            .host
            .call_tool_titled(caller, Some(&self.work), &ws, &plugin, "deploy", &args)
            .await
            .unwrap();
        assert!(!outcome.is_error, "{}", outcome.content);
        serde_json::from_str(&outcome.content)
            .unwrap_or_else(|e| panic!("{e}: {}", outcome.content))
    }

    async fn view(&self, handler: &str, args: Value) -> Value {
        let ws = ws();
        let call = self.host.call_view(&ws, "gatekeeper", None, handler, args);
        tokio::time::timeout(Duration::from_secs(30), call)
            .await
            .expect("answered in time")
            .unwrap()
    }

    /// The `confirm` entries of Activity: target, outcome and reason.
    fn logged(&self) -> Vec<(String, ActivityOutcome, String)> {
        self.activity
            .activities()
            .into_iter()
            .filter(|a| a.interface == ActivityInterface::Confirm)
            .map(|a| (a.target, a.outcome, a.reason.unwrap_or_default()))
            .collect()
    }
}

fn confirmed() -> ConfirmAskAnswer {
    ConfirmAskAnswer {
        decision: ConfirmAskDecision::Confirmed,
        choice: None,
        options: None,
        reason: None,
        unattended: false,
    }
}

#[tokio::test]
async fn the_persons_answer_reaches_the_plugin_confirmed_or_declined() {
    let w = world(Duration::from_secs(30));
    let pump = w.desk.pump(&conv(), &gatekeeper());
    for (given, said) in [
        (confirmed(), json!({ "decision": "confirmed" })),
        (
            ConfirmAskAnswer::declined("Not on a Friday"),
            json!({ "decision": "declined", "reason": "Not on a Friday" }),
        ),
    ] {
        let engine = async {
            let taken = pump.next().await;
            assert_eq!(taken.question.conversation, conv());
            assert_eq!(taken.question.plugin_name, "Gatekeeper");
            assert_eq!(taken.question.params.target.as_deref(), Some("acme/site"));
            assert_eq!(
                taken.question.params.type_to_confirm.as_deref(),
                Some("production")
            );
            taken.answer(given);
        };
        let (answer, ()) = tokio::join!(w.call(json!({ "ask": ask() })), engine);
        assert_eq!(answer, json!({ "result": said }));
    }
    let logged = w.logged();
    let reasons: Vec<&str> = logged.iter().map(|l| l.2.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "asked the person: Deploy main to production",
            "confirmed by the person: Deploy main to production",
            "asked the person: Deploy main to production",
            "declined (Not on a Friday): Deploy main to production",
        ]
    );
    assert!(logged.iter().all(|l| l.0 == "acme/site"));
    assert_eq!(logged[3].1, ActivityOutcome::Refused);
    assert!(
        logged.iter().all(|l| !l.2.contains("deploy.yml")),
        "never the details"
    );
}

#[tokio::test]
async fn only_a_conversations_tool_call_may_ask() {
    let w = world(Duration::from_secs(30));
    let _pump = w.desk.pump(&conv(), &gatekeeper());
    let refused = w.view("askFromView", json!({ "ask": ask() })).await;
    assert_eq!(refused["error"]["code"], -32001, "{refused}");
    let words = refused["error"]["message"].as_str().unwrap();
    assert!(words.starts_with("no conversation is calling"), "{words}");
    // A forged id (no message in flight has it) names no conversation either.
    let forged = w.call(json!({ "ask": ask(), "serving": 999 })).await;
    assert_eq!(forged["error"]["code"], -32001, "{forged}");
    let bad = w.call(json!({ "ask": { "action": "Deploy" } })).await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}

#[tokio::test]
async fn a_second_ask_of_the_same_call_is_refused_while_the_first_waits() {
    let w = world(Duration::from_secs(30));
    let pump = w.desk.pump(&conv(), &gatekeeper());
    let engine = async {
        let taken = pump.next().await;
        // Leave the second ask time to arrive and be refused before answering the first.
        tokio::time::sleep(Duration::from_millis(500)).await;
        taken.answer(confirmed());
    };
    let (both, ()) = tokio::join!(w.call(json!({ "ask": ask(), "twice": true })), engine);
    let codes: Vec<&Value> = both
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.get("result").unwrap_or(&r["error"]["code"]))
        .collect();
    assert!(
        codes.contains(&&json!({ "decision": "confirmed" })),
        "{both}"
    );
    assert!(codes.contains(&&json!(-32001)), "{both}");
}

#[tokio::test]
async fn the_calls_clock_is_paused_while_the_person_reads() {
    // The call may run 1 s; the person takes 2.5 s; the call still ends well.
    let w = world(Duration::from_secs(1));
    let pump = w.desk.pump(&conv(), &gatekeeper());
    let engine = async {
        let taken = pump.next().await;
        tokio::time::sleep(Duration::from_millis(2500)).await;
        taken.answer(confirmed());
    };
    let (answer, ()) = tokio::join!(w.call(json!({ "ask": ask() })), engine);
    assert_eq!(answer, json!({ "result": { "decision": "confirmed" } }));
}

#[tokio::test]
async fn a_stop_answers_the_plugin_declined_stopped() {
    let w = world(Duration::from_secs(30));
    let pump = w.desk.pump(&conv(), &gatekeeper());
    {
        // The turn shows the card, then a Stop drops the call and, with it, the question.
        let call = w.call(json!({ "ask": ask() }));
        tokio::pin!(call);
        let taken = tokio::select! {
            taken = pump.next() => taken,
            _ = &mut call => panic!("the call ended before asking"),
        };
        drop(taken);
    }
    let mut last = Value::Null;
    for _ in 0..50 {
        last = w.view("last", json!({})).await;
        if !last.is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        last,
        json!({ "result": { "decision": "declined", "reason": STOPPED } })
    );
}

#[tokio::test]
async fn choices_reach_the_card_and_the_pick_reaches_the_plugin() {
    let w = world(Duration::from_secs(30));
    let pump = w.desk.pump(&conv(), &gatekeeper());
    let with_choices = json!({ "action": "Finish the worktree", "details": "3 commits ahead.",
        "choices": [
            { "id": "push", "title": "End and push to a branch", "icon": "upload" },
            { "id": "discard", "title": "End and discard", "danger": true },
        ] });
    let picked = ConfirmAskAnswer {
        choice: Some("push".into()),
        options: Some(serde_json::Map::from_iter([(
            "remote".to_owned(),
            json!("origin"),
        )])),
        ..confirmed()
    };
    let cancelled = ConfirmAskAnswer::declined(CANCELLED);
    for (given, said) in [
        (
            picked,
            json!({ "decision": "confirmed", "choice": "push",
                "options": { "remote": "origin" } }),
        ),
        (
            cancelled,
            json!({ "decision": "declined", "reason": "cancelled" }),
        ),
    ] {
        let engine = async {
            let taken = pump.next().await;
            let ids: Vec<&str> = taken.question.params.choice_ids().collect();
            assert_eq!(ids, ["push", "discard"]);
            taken.answer(given);
        };
        let (answer, ()) = tokio::join!(w.call(json!({ "ask": with_choices.clone() })), engine);
        assert_eq!(answer, json!({ "result": said }));
    }
    let reasons: Vec<String> = w.logged().into_iter().map(|l| l.2).collect();
    assert_eq!(
        reasons,
        [
            "asked the person: Finish the worktree",
            "confirmed by the person: Finish the worktree (push)",
            "asked the person: Finish the worktree",
            "declined (cancelled): Finish the worktree",
        ]
    );
    // Choices with `typeToConfirm`, or a single one, are bad params.
    let mut typed = with_choices.clone();
    typed["typeToConfirm"] = json!("production");
    let one = json!({ "action": "Finish", "details": "d",
        "choices": [{ "id": "push", "title": "Push" }] });
    for bad in [typed, one] {
        let refused = w.call(json!({ "ask": bad })).await;
        assert_eq!(refused["error"]["code"], -32602, "{refused}");
    }
}
