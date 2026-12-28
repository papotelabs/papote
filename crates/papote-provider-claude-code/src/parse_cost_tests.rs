//! The parser on a result's own cost (`model_usage_since_last_result`): given before what the
//! result says, when it is usable, and never the session's total.

use super::*;
use serde_json::json;

/// A result line: `extra` over a good result whose session total is $4.20.
fn result(extra: Value) -> String {
    let mut v = json!({"type": "result", "subtype": "success", "is_error": false,
        "result": "ok", "terminal_reason": "completed", "total_cost_usd": 4.2,
        "modelUsage": {"claude-opus-5-6": {"outputTokens": 90_000, "costUSD": 4.2}}});
    if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        v.extend(extra.clone());
    }
    v.to_string()
}

/// This process's calls since its last result: debug-1-b-t5's, as `claude` 2.1.358 wrote them.
fn own(cost: Value) -> Value {
    json!({"model_usage_since_last_result": {"claude-opus-5-6": {"inputTokens": 8,
        "outputTokens": 4249, "cacheReadInputTokens": 136_319,
        "cacheCreationInputTokens": 57816, "cacheCreationEphemeral5mInputTokens": 0,
        "cacheCreationEphemeral1hInputTokens": 57816, "costUSD": cost}}})
}

fn fed(line: &str) -> Vec<Parsed> {
    Parser::default().feed(line, 1_000)
}

const COST: Parsed = Parsed::Cost { micros: 574_804 };

#[test]
fn a_good_result_gives_its_own_cost_before_it_ends() {
    assert_eq!(fed(&result(own(json!(0.5748038)))), [COST, Parsed::Done]);
}

#[test]
fn after_a_resume_the_session_total_is_not_taken() {
    // `total_cost_usd` and `modelUsage` hold the whole session ($4.20); the process ran $0.57.
    let out = fed(&result(own(json!(0.5748038))));
    assert!(!out.contains(&Parsed::Cost { micros: 4_200_000 }));
    assert_eq!(out[0], COST);
    // And with nothing of its own, the total is no stand-in.
    assert_eq!(fed(&result(json!({}))), [Parsed::Done]);
}

#[test]
fn a_result_without_a_usable_cost_gives_none() {
    for extra in [
        json!({"model_usage_since_last_result": {}}),
        json!({"model_usage_since_last_result": null}),
        own(Value::Null),
        own(json!("0.57")),
        own(json!(-0.57)),
        // Tokens at no cost: the estimate stands.
        own(json!(0)),
    ] {
        assert_eq!(fed(&result(extra.clone())), [Parsed::Done], "{extra}");
    }
}

#[test]
fn a_result_at_the_budget_and_a_failed_one_give_their_cost_first() {
    let mut budget = own(json!(0.5748038));
    budget["subtype"] = json!("error_max_budget_usd");
    budget["is_error"] = json!(true);
    assert_eq!(fed(&result(budget)), [COST, Parsed::BudgetReached]);

    let mut failed = own(json!(0.5748038));
    failed["subtype"] = json!("error_during_execution");
    failed["is_error"] = json!(true);
    failed["result"] = json!("boom");
    let out = fed(&result(failed));
    assert_eq!(out[0], COST);
    assert!(matches!(&out[1], Parsed::Failed(e) if e.message == "boom"));
    assert_eq!(out.len(), 2);
}

#[test]
fn a_lost_session_gives_no_cost() {
    let mut lost = own(json!(0.5748038));
    lost["subtype"] = json!("error_during_execution");
    lost["is_error"] = json!(true);
    lost["errors"] = json!(["No conversation found with session ID: u-1"]);
    assert_eq!(fed(&result(lost)), [Parsed::SessionLost]);
}
