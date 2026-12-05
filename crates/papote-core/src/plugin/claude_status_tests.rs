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

#[test]
fn the_answer_names_no_conversation() -> Result<(), String> {
    let status = ClaudeStatus {
        cli: ClaudeCli::from_check(&ClaudeCheck::not_found(), None),
        plan: latest_plan(&[conv(1, 10, Some(plan("allowed", Some(5))))?]),
    };
    let text = serde_json::to_string(&status).map_err(|e| e.to_string())?;
    assert!(
        !text.contains("c_") && !text.contains("secret title"),
        "{text}"
    );
    assert!(text.contains(r#""reportedAt":5"#), "{text}");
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
        config_dir: Some(PathBuf::from("/x/.claude")),
    };
    let cli = ClaudeCli::from_check(&check, Some(Timestamp(42)));
    let v = serde_json::to_value(&cli).map_err(|e| e.to_string())?;
    assert_eq!(
        v,
        json!({
            "found": true, "path": "/bin/claude", "version": "2.1.319", "signedIn": true,
            "signInMethod": "claude.ai", "subscription": "max", "problem": null,
            "configDir": "/x/.claude", "detectedAt": 42,
        })
    );
    let none = ClaudeCli::from_check(&ClaudeCheck::not_found(), None);
    assert!(!none.found && !none.signed_in && none.path.is_none());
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
