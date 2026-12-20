//! The protocol against a stand-in host: `status.read` passing the core's answer on (prices
//! included), asking for a Detect only when told, and refusing what is not Mammouth's status. The
//! stand-in and the checks every keyed provider's plugin passes are
//! `papote-keyed-provider-plugin`'s (`testing`), run here on this plugin and a status of its own
//! provider.

use crate::plugin::{Mammouth, check};
use papote_keyed_provider_plugin::testing;
use serde_json::Value;

const STATUS: &str = r#"{ "provider": "mammouth", "label": "Mammouth", "state": "available",
  "detail": "Key from MAMMOUTH_API_KEY · 2 models listed", "problem": null, "isDefault": false,
  "key": { "found": "env", "variable": "MAMMOUTH_API_KEY", "secret": "apiKey" },
  "models": [ { "id": "claude-opus-5-5", "label": "Claude Opus 5.5", "price": { "input": 4.0, "output": 20.0 } },
    { "id": "mammouth-recommended", "label": "Mammouth recommended", "price": null } ],
  "modelsFrom": "api", "listFailed": null,
  "tiers": [ { "tier": "balanced", "model": "claude-sonnet-5-5", "saved": null,
    "suggested": "claude-sonnet-5-5", "standsIn": null } ],
  "detectedAt": 1765000000000 }"#;

#[test]
fn passes_the_core_answer_on_prices_included() {
    let (status, asked) = testing::read_status(STATUS, Mammouth::new);
    assert_eq!(status["key"]["found"], "env");
    assert_eq!(status["models"][0]["id"], "claude-opus-5-5");
    assert_eq!(status["models"][0]["price"]["output"], 20.0);
    assert_eq!(status["models"][1]["price"], Value::Null);
    assert_eq!(status["tiers"][0]["tier"], "balanced");
    assert_eq!(asked, ["{}"]);
}

#[test]
fn detects_again_only_when_asked() {
    testing::detects_again_only_when_asked(STATUS, Mammouth::new);
}

#[test]
fn a_refusal_of_the_core_is_said_in_its_words() {
    testing::says_a_refusal_of_the_core_in_its_words(Mammouth::new);
}

#[test]
fn refuses_an_answer_that_is_not_mammouth_status() {
    testing::refuses_an_answer_that_is_no_json(Mammouth::new);
    testing::refuses_what_is_not_its_status(STATUS, "mistral", check);
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    testing::answers_mcp_with_no_tool("mammouth", Mammouth::new);
}
