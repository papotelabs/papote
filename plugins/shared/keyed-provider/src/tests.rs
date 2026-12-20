//! The handler and the check on their own, with their exact words (the views show them), then
//! the `testing` checks against a plugin that is nothing but this crate's handler.

use crate::testing::{self, shared};
use crate::{Host, check, handle, read_status};
use papote_plugin_sdk::{Outbox, Plugin, RpcError};
use serde_json::{Value, json};

const STATUS: &str = r#"{ "provider": "stub", "key": { "found": "none" }, "models": [],
  "tiers": [], "detectedAt": 1765000000000 }"#;

struct Stub(Box<dyn Host>);

impl Plugin for Stub {
    const NAME: &'static str = "stub";
    const VERSION: &'static str = "0.0.0";

    fn handle(&mut self, method: &str, params: &Value, _: &mut Outbox) -> Result<Value, RpcError> {
        handle(self.0.as_mut(), Self::NAME, method, params)
    }
}

#[test]
fn check_says_what_the_answer_lacks() {
    let own: Value = serde_json::from_str(STATUS).unwrap();
    assert_eq!(check(&own, "stub"), Ok(()));
    assert_eq!(
        check(&own, "other").unwrap_err(),
        r#"Papote answered for another provider ("stub")"#
    );
    assert_eq!(
        check(&json!("stub"), "stub").unwrap_err(),
        "Papote's answer is not an object"
    );
    let no_key = json!({ "provider": "stub", "models": [], "tiers": [] });
    assert_eq!(
        check(&no_key, "stub").unwrap_err(),
        "Papote's answer says nothing of the API key"
    );
    for lacking in [
        json!({ "provider": "stub", "key": {}, "tiers": [] }),
        json!({ "provider": "stub", "key": {}, "models": [] }),
    ] {
        assert_eq!(
            check(&lacking, "stub").unwrap_err(),
            "Papote's answer has no models or no tiers"
        );
    }
}

#[test]
fn read_status_wraps_the_checked_answer() {
    let mut host = shared(Ok(STATUS.into()));
    let got = read_status(&mut host, "stub", &json!({ "refresh": false })).unwrap();
    assert_eq!(got["status"]["key"]["found"], "none");
    assert_eq!(host.asked(), ["{}"]);
    // The same answer, read by another provider's plugin, is refused after the one call.
    assert!(read_status(&mut host, "other", &Value::Null).is_err());
    assert_eq!(host.asked().len(), 2);
}

#[test]
fn handle_knows_status_read_only() {
    let mut host = shared(Ok(STATUS.into()));
    assert!(handle(&mut host, "stub", "status.read", &json!({})).is_ok());
    assert!(handle(&mut host, "stub", "status.write", &json!({})).is_err());
    assert_eq!(host.asked().len(), 1, "an unknown method asks nothing");
}

#[test]
fn the_shared_checks_pass_on_the_handler_alone() {
    let (status, asked) = testing::read_status(STATUS, Stub);
    assert_eq!(status["provider"], "stub");
    assert_eq!(asked, ["{}"]);
    testing::detects_again_only_when_asked(STATUS, Stub);
    testing::says_a_refusal_of_the_core_in_its_words(Stub);
    testing::refuses_an_answer_that_is_no_json(Stub);
    testing::refuses_what_is_not_its_status(STATUS, "other", |status| check(status, "stub"));
    testing::answers_mcp_with_no_tool("stub", Stub);
}
