use super::*;
use crate::conversation::Conversation;
use crate::outside::PlanWindow;
use serde_json::json;
use std::path::PathBuf;

const ULID: &str = "01HZX3K9Q4M7T2B8C5D6E7F8G9";

/// A conversation updated at `updated`, holding `plan` in its outside session when given.
fn conv(n: u8, updated: i64, plan: Option<Value>) -> Result<Conversation, String> {
    let id = format!("c_{}{n}", &ULID[..ULID.len() - 1]);
    let mut v = json!({
        "id": id, "workspace": null, "title": "secret title", "state": "your-turn",
        "provider": "claude-code", "model": "m", "costMicros": 0,
        "createdAt": 1, "updatedAt": updated,
    });
    if let Some(plan) = plan {
        v["outsideSession"] = json!({ "provider": "claude-code", "sessionId": "s", "plan": plan });
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

fn plan(status: &str, reported_at: Option<i64>) -> Value {
    let mut v = json!({
        "status": status, "limitType": "five_hour", "resetsAt": 1_763_748_600,
        "fiveHour": { "utilization": 0.53, "resetsAt": 1_763_748_600 },
        "sevenDay": null, "usingOverage": false,
    });
    if let Some(at) = reported_at {
        v["reportedAt"] = json!(at);
    }
    v
}

#[test]
fn no_conversation_with_a_plan_answers_none() -> Result<(), String> {
    assert_eq!(latest_plan(&[]), None);
    assert_eq!(latest_plan(&[conv(1, 50, None)?, conv(2, 60, None)?]), None);
    Ok(())
}

#[test]
fn the_latest_report_wins_and_an_old_one_dates_from_its_conversation() -> Result<(), String> {
    let convs = [
        conv(1, 900, Some(plan("old-but-updated", None)))?,
        conv(2, 100, Some(plan("latest", Some(800))))?,
        conv(3, 950, Some(plan("earlier", Some(700))))?,
        conv(4, 999, None)?,
    ];
    // Conversation 1's report predates `reportedAt`: its `updatedAt` (900) stands in and wins.
    let got = latest_plan(&convs).ok_or("no plan")?;
    assert_eq!(got.status, "old-but-updated");
    assert_eq!(got.reported_at, Some(Timestamp(900)));
    let got = latest_plan(&convs[1..]).ok_or("no plan")?;
    assert_eq!(got.status, "latest");
    assert_eq!(got.reported_at, Some(Timestamp(800)));
    assert_eq!(
        got.five_hour,
        Some(PlanWindow {
            utilization: 0.53,
            resets_at: Some(1_763_748_600)
        })
    );
    Ok(())
}

fn window(utilization: f64) -> PlanWindow {
    PlanWindow {
        utilization,
        resets_at: None,
    }
}

fn only(status: &str) -> PlanUsage {
    PlanUsage {
        status: status.into(),
        limit_type: None,
        resets_at: None,
        five_hour: None,
        seven_day: None,
        seven_day_overage: None,
        models: None,
        using_overage: false,
        reported_at: None,
    }
}

#[test]
fn fill_from_keeps_present_windows_and_takes_missing_ones() {
    let mut new = only("new");
    new.seven_day = Some(window(0.2));
    new.models = Some([("fable".to_owned(), window(0.5))].into());
    let mut old = only("old");
    old.five_hour = Some(window(0.1));
    old.seven_day = Some(window(0.9));
    old.models = Some(
        [
            ("fable".to_owned(), window(0.8)),
            ("opus".to_owned(), window(0.4)),
        ]
        .into(),
    );
    new.fill_from(&old);
    assert_eq!(new.status, "new");
    assert_eq!(new.five_hour, Some(window(0.1)));
    assert_eq!(new.seven_day, Some(window(0.2)), "the newer window wins");
    let models = new.models.as_ref().expect("models");
    assert_eq!(models["fable"], window(0.5));
    assert_eq!(models["opus"], window(0.4));

    let mut none = only("a");
    none.fill_from(&only("b"));
    assert_eq!(none.models, None);
}

#[test]
fn fill_from_moves_an_old_overage_model_out_of_models() {
    // A report saved before `seven_day_overage` existed holds that window as a model.
    let mut old = only("old");
    old.models = Some(
        [
            ("overage_included".to_owned(), window(0.3)),
            ("fable".to_owned(), window(0.4)),
        ]
        .into(),
    );
    let mut new = only("new");
    new.fill_from(&old);
    let models = new.models.as_ref().expect("models");
    assert!(!models.contains_key("overage_included"), "{models:?}");
    assert_eq!(models["fable"], window(0.4));
    assert_eq!(new.seven_day_overage, Some(window(0.3)));

    // A newer overage window wins, and no model left means `None`.
    old.models = Some([("overage_included".to_owned(), window(0.3))].into());
    let mut newer = only("newer");
    newer.seven_day_overage = Some(window(0.7));
    newer.fill_from(&old);
    assert_eq!(newer.models, None);
    assert_eq!(newer.seven_day_overage, Some(window(0.7)));
}

#[test]
fn the_latest_report_is_filled_from_older_conversations() -> Result<(), String> {
    let mut newest = plan("newest", Some(300));
    newest["fiveHour"] = Value::Null;
    newest["sevenDay"] = json!({ "utilization": 0.16, "resetsAt": 7 });
    let mut mid = plan("mid", Some(200));
    mid["sevenDay"] = json!({ "utilization": 0.99, "resetsAt": 8 });
    mid["fiveHour"] = json!({ "utilization": 0.3, "resetsAt": 9 });
    let mut old = plan("old", Some(100));
    old["fiveHour"] = Value::Null;
    old["models"] = json!({ "fable": { "utilization": 0.6, "resetsAt": 5 } });
    let convs = [
        conv(1, 1, Some(old))?,
        conv(2, 1, Some(newest))?,
        conv(3, 1, Some(mid))?,
    ];
    let got = latest_plan(&convs).ok_or("no plan")?;
    assert_eq!(got.status, "newest");
    assert_eq!(got.reported_at, Some(Timestamp(300)));
    assert_eq!(got.seven_day.as_ref().map(|w| w.utilization), Some(0.16));
    assert_eq!(got.five_hour.as_ref().map(|w| w.utilization), Some(0.3));
    let models = got.models.ok_or("no models")?;
    assert_eq!(models["fable"].utilization, 0.6);
    Ok(())
}

#[test]
fn the_answer_names_no_conversation() -> Result<(), String> {
    let status = ClaudeStatus::new(
        ClaudeCli::from_check(&ClaudeCheck::not_found(), None),
        latest_plan(&[conv(1, 10, Some(plan("allowed", Some(5))))?]),
    );
    let text = serde_json::to_string(&status).map_err(|e| e.to_string())?;
    assert!(
        !text.contains("c_") && !text.contains("secret title"),
        "{text}"
    );
    assert!(text.contains(r#""reportedAt":5"#), "{text}");
    Ok(())
}

/// `planPending` is written only while true, and an answer without it reads as not pending: a
/// plugin built before it sees the same answer as before.
#[test]
fn plan_pending_is_absent_unless_a_reading_runs() -> Result<(), String> {
    let status = ClaudeStatus::new(ClaudeCli::from_check(&ClaudeCheck::not_found(), None), None);
    let v = serde_json::to_value(&status).map_err(|e| e.to_string())?;
    assert_eq!(v.get("planPending"), None);
    assert_eq!(v["plan"], Value::Null, "the key stays, null");
    let back: ClaudeStatus = serde_json::from_value(v).map_err(|e| e.to_string())?;
    assert!(!back.plan_pending);
    let pending = status.with_plan_pending(true);
    let v = serde_json::to_value(&pending).map_err(|e| e.to_string())?;
    assert_eq!(v["planPending"], true);
    Ok(())
}

#[test]
fn the_cli_line_is_the_check_in_the_answers_words() -> Result<(), String> {
    let check = ClaudeCheck {
        path: Some(PathBuf::from("/bin/claude")),
        version: Some("2.1.319".into()),
        sign_in: Some("claude.ai".into()),
        problem: None,
        subscription: Some("max".into()),
        email: Some("a@b.c".into()),
        org_name: Some("Acme".into()),
        config_dir: Some(PathBuf::from("/x/.claude")),
    };
    let cli = ClaudeCli::from_check(&check, Some(Timestamp(42)));
    let v = serde_json::to_value(&cli).map_err(|e| e.to_string())?;
    assert_eq!(
        v,
        json!({
            "found": true, "path": "/bin/claude", "version": "2.1.319", "signedIn": true,
            "signInMethod": "claude.ai", "subscription": "max", "email": "a@b.c",
            "orgName": "Acme", "problem": null, "configDir": "/x/.claude", "detectedAt": 42,
        })
    );
    let none = ClaudeCli::from_check(&ClaudeCheck::not_found(), None);
    assert!(!none.found && !none.signed_in && none.path.is_none());
    let v = serde_json::to_value(&none).map_err(|e| e.to_string())?;
    assert_eq!((&v["email"], &v["orgName"]), (&Value::Null, &Value::Null));
    Ok(())
}

#[test]
fn refresh_is_false_unless_said_and_must_be_a_boolean() {
    assert_eq!(refresh_param(&Value::Null), Ok(false));
    assert_eq!(refresh_param(&json!({})), Ok(false));
    assert_eq!(refresh_param(&json!({ "other": 1 })), Ok(false));
    assert_eq!(refresh_param(&json!({ "refresh": true })), Ok(true));
    assert_eq!(refresh_param(&json!({ "refresh": false })), Ok(false));
    for bad in [
        json!({ "refresh": "yes" }),
        json!({ "refresh": 1 }),
        json!({ "refresh": null }),
        json!([true]),
        json!("refresh"),
    ] {
        assert!(refresh_param(&bad).is_err(), "{bad}");
    }
}
