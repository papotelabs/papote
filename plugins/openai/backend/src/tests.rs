//! The protocol against a stand-in host: `status.read` passing the core's answer on, asking for a
//! Detect only when told, and refusing what is not OpenAI's status. The stand-in and the checks
//! every keyed provider's plugin passes are `papote-keyed-provider-plugin`'s (`testing`), run
//! here on this plugin and a status of its own provider.

use crate::plugin::{OpenAi, check};
use papote_keyed_provider_plugin::testing;

const STATUS: &str = r#"{ "provider": "openai", "label": "OpenAI", "state": "available",
  "detail": "Key from OPENAI_API_KEY · 2 models listed", "problem": null, "isDefault": false,
  "key": { "found": "env", "variable": "OPENAI_API_KEY", "secret": "apiKey" },
  "models": [ { "id": "gpt-5.2", "label": "GPT-5.2", "price": null } ],
  "modelsFrom": "api", "listFailed": null,
  "tiers": [ { "tier": "balanced", "model": "gpt-5.1", "saved": null,
    "suggested": "gpt-5.1", "standsIn": null } ],
  "detectedAt": 1765000000000 }"#;

#[test]
fn passes_the_core_answer_on() {
    let (status, asked) = testing::read_status(STATUS, OpenAi::new);
    assert_eq!(status["key"]["found"], "env");
    assert_eq!(status["models"][0]["id"], "gpt-5.2");
    assert_eq!(status["tiers"][0]["tier"], "balanced");
    assert_eq!(asked, ["{}"]);
}

#[test]
fn detects_again_only_when_asked() {
    testing::detects_again_only_when_asked(STATUS, OpenAi::new);
}

#[test]
fn a_refusal_of_the_core_is_said_in_its_words() {
    testing::says_a_refusal_of_the_core_in_its_words(OpenAi::new);
}

#[test]
fn refuses_an_answer_that_is_not_openai_status() {
    testing::refuses_an_answer_that_is_no_json(OpenAi::new);
    testing::refuses_what_is_not_its_status(STATUS, "mammouth", check);
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    testing::answers_mcp_with_no_tool("openai", OpenAi::new);
}
