//! The protocol against a stand-in host: `status.read` passing the core's answer on, asking for a
//! Detect only when told, and refusing what is not Mistral's status. The stand-in and the checks
//! every keyed provider's plugin passes are `papote-keyed-provider-plugin`'s (`testing`), run
//! here on this plugin and a status of its own provider.

use crate::plugin::{Mistral, check};
use papote_keyed_provider_plugin::testing;

const STATUS: &str = r#"{ "provider": "mistral", "label": "Mistral", "state": "available",
  "detail": "Key from MISTRAL_API_KEY · 2 models listed", "problem": null, "isDefault": false,
  "key": { "found": "env", "variable": "MISTRAL_API_KEY", "secret": "apiKey" },
  "models": [ { "id": "mistral-large-latest", "label": "Mistral Large", "price": null } ],
  "modelsFrom": "api", "listFailed": null,
  "tiers": [ { "tier": "balanced", "model": "mistral-medium-latest", "saved": null,
    "suggested": "mistral-medium-latest", "standsIn": null } ],
  "detectedAt": 1765000000000 }"#;

#[test]
fn passes_the_core_answer_on() {
    let (status, asked) = testing::read_status(STATUS, Mistral::new);
    assert_eq!(status["key"]["found"], "env");
    assert_eq!(status["models"][0]["id"], "mistral-large-latest");
    assert_eq!(status["tiers"][0]["tier"], "balanced");
    assert_eq!(asked, ["{}"]);
}

#[test]
fn detects_again_only_when_asked() {
    testing::detects_again_only_when_asked(STATUS, Mistral::new);
}

#[test]
fn a_refusal_of_the_core_is_said_in_its_words() {
    testing::says_a_refusal_of_the_core_in_its_words(Mistral::new);
}

#[test]
fn refuses_an_answer_that_is_not_mistral_status() {
    testing::refuses_an_answer_that_is_no_json(Mistral::new);
    testing::refuses_what_is_not_its_status(STATUS, "mammouth", check);
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    testing::answers_mcp_with_no_tool("mistral", Mistral::new);
}
