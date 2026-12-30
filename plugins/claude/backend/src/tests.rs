//! The protocol against a stand-in host: the handlers, a failure of one source leaving the
//! others' handlers answering, and what every CLI provider's plugin shares (the status read, the
//! settings: `papote-cli-provider-plugin`'s scenarios).

use crate::plugin::{Claude, Host};
use crate::service_status::SUMMARY_URL;
use papote_cli_provider_plugin::testing::{self, MINOR_SUMMARY, Net, Rig, ask};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const CLAUDE: &str = r#"{ "cli": { "found": true, "path": "C:\\c\\claude.exe", "version": "2.1.319", "signedIn": true,
  "signInMethod": "claude.ai", "subscription": "max", "email": "a@b.c", "orgName": "Acme", "problem": null,
  "configDir": null, "detectedAt": 1 },
  "plan": { "reportedAt": 5, "status": "allowed", "limitType": null, "resetsAt": null,
  "fiveHour": { "utilization": 0.5, "resetsAt": 100 }, "sevenDay": null, "usingOverage": false } }"#;

struct Fake {
    claude: Result<String, String>,
    asked: Vec<String>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            claude: Ok(CLAUDE.into()),
            asked: Vec::new(),
        }
    }
}

/// The fake, shared between the plugin and the test that changes it between messages.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn claude_status(&mut self, params: &str) -> Result<String, String> {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(params.to_owned());
        fake.claude.clone()
    }
}

struct Setup {
    host: Shared,
    net: Net,
}

impl Setup {
    fn of(fake: Fake) -> Self {
        Setup {
            host: Shared(Rc::new(RefCell::new(fake))),
            ..Setup::ready()
        }
    }
}

impl Rig for Setup {
    type Plugin = Claude;
    const URL: &'static str = SUMMARY_URL;
    const HOST: &'static str = "status.claude.com";

    fn page() -> Vec<u8> {
        MINOR_SUMMARY.as_bytes().to_vec()
    }
    fn with_net(net: Net) -> Self {
        Setup {
            host: Shared::default(),
            net,
        }
    }
    fn net(&self) -> &Net {
        &self.net
    }
    fn plugin(&self) -> Claude {
        Claude::new(Box::new(self.host.clone()), Box::new(self.net.clone()))
    }
}

#[test]
fn serves_the_protocol_every_cli_provider_serves() {
    testing::protocol::<Setup>("claude");
}

#[test]
fn cli_and_quota_come_from_claude_status() {
    let setup = Setup::ready();
    let mut s = setup.started();
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(cli["result"]["cli"]["version"], "2.1.319");
    // The account passes through untouched, for the views to draw.
    assert_eq!(cli["result"]["cli"]["email"], "a@b.c");
    assert_eq!(cli["result"]["cli"]["orgName"], "Acme");
    assert_eq!(cli["result"].get("plan"), None);
    let quota = ask(&mut s, "quota.read", Value::Null);
    assert_eq!(quota["result"]["plan"]["fiveHour"]["utilization"], 0.5);
    assert_eq!(setup.host.0.borrow().asked, ["{}", "{}"]);
}

#[test]
fn look_again_asks_the_core_to_detect() {
    let setup = Setup::ready();
    let mut s = setup.started();
    ask(&mut s, "cli.inspect", json!({ "refresh": true }));
    assert_eq!(setup.host.0.borrow().asked, [r#"{"refresh":true}"#]);
    let bad = ask(&mut s, "cli.inspect", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
    let unknown = ask(&mut s, "quota.read", json!({ "x": 1 }));
    assert_eq!(unknown["error"]["code"], -32602);
}

#[test]
fn no_turn_yet_is_a_null_plan() {
    let setup = Setup::of(Fake {
        claude: Ok(r#"{ "cli": { "found": false, "signedIn": false }, "plan": null }"#.into()),
        ..Fake::default()
    });
    let mut s = setup.started();
    assert_eq!(
        ask(&mut s, "quota.read", json!({}))["result"],
        json!({ "plan": null })
    );
}

#[test]
fn a_reading_still_running_is_forwarded_by_both_handlers() {
    let pending = CLAUDE.replacen("\"plan\":", "\"planPending\": true, \"plan\":", 1);
    let setup = Setup::of(Fake {
        claude: Ok(pending),
        ..Fake::default()
    });
    let mut s = setup.started();
    let quota = ask(&mut s, "quota.read", json!({}));
    assert_eq!(quota["result"]["planPending"], true);
    assert_eq!(quota["result"]["plan"]["fiveHour"]["utilization"], 0.5);
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["planPending"],
        true
    );
    // Absent once nothing runs, as the core leaves it out; anything but `true` too.
    for answer in [
        CLAUDE.to_owned(),
        CLAUDE.replacen("\"plan\":", "\"planPending\": \"yes\", \"plan\":", 1),
    ] {
        setup.host.0.borrow_mut().claude = Ok(answer);
        for handler in ["quota.read", "cli.inspect"] {
            let got = ask(&mut s, handler, json!({}));
            assert_eq!(got["result"].get("planPending"), None, "{handler}: {got}");
        }
    }
}

#[test]
fn an_answer_with_no_plan_key_is_refused() {
    let setup = Setup::of(Fake {
        claude: Ok(r#"{ "cli": { "found": true } }"#.into()),
        ..Fake::default()
    });
    let mut s = setup.started();
    let quota = ask(&mut s, "quota.read", json!({}));
    assert!(
        quota["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no plan"),
        "{quota}"
    );
}

#[test]
fn a_failed_claude_status_leaves_the_service_status_answering() {
    let setup = Setup::of(Fake {
        claude: Err("Papote is stopping".into()),
        ..Fake::default()
    });
    let mut s = setup.started();
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(cli["error"]["message"], "Papote is stopping");
    let quota = ask(&mut s, "quota.read", json!({}));
    assert_eq!(quota["error"]["code"], -32000);
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(status["result"]["status"]["indicator"], "minor");
    setup.host.0.borrow_mut().claude = Ok("not json".into());
    assert!(
        ask(&mut s, "quota.read", json!({}))["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no JSON")
    );
}

#[test]
fn a_failed_status_page_leaves_claude_status_answering() {
    let setup = Setup::with_net(Net::new(
        SUMMARY_URL,
        Err("refused by the Papote sandbox: status.claude.com".into()),
    ));
    let mut s = setup.started();
    assert!(ask(&mut s, "status.read", json!({})).get("error").is_some());
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["found"],
        true
    );
}
