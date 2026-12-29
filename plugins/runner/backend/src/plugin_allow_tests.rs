//! The `allow` card and the agents' ways to an approval (`plugin_allow.rs`): `ask_allow`'s card
//! and its already-allowed answer, `start`'s needs-ok answer carrying the card, the card's
//! `script` read, and `allow_script` recording an agent's approval, refused on a changed digest.

use super::*;
use crate::testing::{Desk, FakeCore, temp_dir};
use papote_plugin_sdk::{ToolCall, ToolResult};
use std::cell::RefCell;
use std::rc::Rc;

struct Rig {
    runner: Runner,
    desk: Rc<RefCell<Desk>>,
    scripts: PathBuf,
    out: Outbox,
}

fn rig() -> Rig {
    let dir = temp_dir("allow");
    let desk = Rc::new(RefCell::new(Desk::default()));
    let scripts = dir.join("workspace").join(".papote").join("runner");
    let runner = Runner::new(Box::new(FakeCore(desk.clone())), &scripts, dir.join("data"));
    Rig { runner, desk, scripts, out: Outbox::default() }
}

/// The conversation an agent's call names.
fn meta() -> Value {
    json!({ "papote/conversation": { "id": "c_4", "title": "Fix the login" } })
}

impl Rig {
    /// Calls tool `name` from the conversation of [`meta`]: its whole result.
    fn tool(&mut self, name: &str, arguments: Value) -> ToolResult {
        let meta = meta();
        self.runner.tool(ToolCall { name, arguments: &arguments, meta: &meta }, &mut self.out)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.runner.handle(method, &params, &mut self.out)
    }

    fn listed(&mut self, name: &str) -> Value {
        let all = self.call("scripts", json!({})).unwrap();
        all["scripts"].as_array().unwrap().iter().find(|s| s["name"] == name).cloned().unwrap_or(Value::Null)
    }

    /// An agent saves `name`: it needs the person's OK.
    fn agent_saves(&mut self, name: &str, arguments: Value) {
        let mut args = arguments;
        args["name"] = json!(name);
        assert!(!self.tool("save_script", args).is_error);
    }
}

#[test]
fn ask_allow_answers_at_once_with_the_card_of_what_the_person_allows() {
    let mut r = rig();
    r.agent_saves("storybook", json!({ "command": "pnpm storybook --port 6006", "cwd": "web", "env": { "PORT": "6006" }, "worktree": true }));
    let result = r.tool("ask_allow", json!({ "name": "STORYBOOK" }));
    assert!(!result.is_error, "{}", result.text);
    assert!(result.text.contains("click Allow on the card") && result.text.contains("do not call ask_allow or start again in a loop"), "{}", result.text);
    let card = result.card.expect("a card");
    assert_eq!(card.kind, "allow");
    let d = &card.data;
    assert_eq!((d["name"].as_str(), d["approval"].as_str()), (Some("storybook"), Some("needs-ok")));
    assert_eq!((d["program"].clone(), d["args"].clone()), (json!("pnpm"), json!(["storybook", "--port", "6006"])));
    assert_eq!((d["cwd"].clone(), d["env"].clone(), d["worktree"].clone()), (json!("web"), json!({ "PORT": "6006" }), json!(true)));
    assert_eq!(d["savedBy"]["title"], "Fix the login");
    assert_eq!(d["digest"], r.listed("storybook")["digest"]);
    assert!(d.get("run").is_none() && d.get("worktreeRuns").is_none(), "the card shows no run: {d}");
    assert!(card.fallback.contains("storybook needs your OK") && card.fallback.contains("Runner tab"), "{}", card.fallback);
    assert_eq!(r.listed("storybook")["approval"], "needs-ok", "showing the card allows nothing");
    assert!(r.desk.borrow().asked.iter().all(|(m, _)| m != "run.start"));
}

#[test]
fn ask_allow_shows_the_line_allowed_before_beside_the_new_one() {
    let mut r = rig();
    r.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    r.agent_saves("dev", json!({ "command": "pnpm dev --host" }));
    let card = r.tool("ask_allow", json!({ "name": "dev" })).card.unwrap();
    assert_eq!(card.data["allowed"]["command"], "pnpm dev");
    assert_eq!(card.data["allowed"]["args"], json!(["dev"]));
    assert_eq!(card.data["line"], "pnpm dev --host");
}

#[test]
fn ask_allow_says_an_allowed_script_is_allowed_with_no_card_and_refuses_an_unknown_one() {
    let mut r = rig();
    r.call("save", json!({ "name": "dev", "command": "pnpm dev" })).unwrap();
    let result = r.tool("ask_allow", json!({ "name": "dev" }));
    assert!(!result.is_error && result.card.is_none());
    assert!(result.text.contains("already allowed"), "{}", result.text);
    let unknown = r.tool("ask_allow", json!({ "name": "nope" }));
    assert!(unknown.is_error && unknown.card.is_none() && unknown.text.contains("no script nope"), "{}", unknown.text);
    std::fs::write(r.scripts.join("runner.json"), r#"{ "version": 1, "scripts": [{ "name": "bad", "command": "" }] }"#).unwrap();
    let invalid = r.tool("ask_allow", json!({ "name": "bad" }));
    assert!(invalid.is_error && invalid.text.contains("cannot run"), "{}", invalid.text);
}

#[test]
fn start_and_restart_of_a_script_that_needs_the_ok_carry_the_card() {
    let mut r = rig();
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    for tool in ["start", "restart"] {
        let result = r.tool(tool, json!({ "name": "dev", "wait": true }));
        assert!(!result.is_error, "a result, so the card is drawn: {}", result.text);
        let said: Value = serde_json::from_str(&result.text).unwrap();
        assert_eq!((said["started"].as_bool(), said["reason"].as_str(), said["script"].as_str()), (Some(false), Some("needs-ok"), Some("dev")));
        assert!(said["message"].as_str().unwrap().contains("Nothing ran"), "{said}");
        let card = result.card.expect("the allow card");
        assert_eq!((card.kind.as_str(), card.data["name"].as_str()), ("allow", Some("dev")));
    }
    assert!(r.desk.borrow().asked.iter().all(|(m, _)| m != "run.start"), "the core is never asked");
}

#[test]
fn the_cards_allow_and_read_reflect_the_file_now() {
    let mut r = rig();
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    let card = r.tool("ask_allow", json!({ "name": "dev" })).card.unwrap();
    let shown = card.data["digest"].as_str().unwrap().to_owned();
    let read = r.call("script", json!({ "name": "DEV" })).unwrap();
    assert_eq!((read["script"]["approval"].as_str(), read["script"]["digest"].as_str()), (Some("needs-ok"), Some(shown.as_str())));
    assert!(read["script"].get("run").is_none());
    r.desk.borrow_mut().asked.clear();
    // Changed since the card was drawn: its Allow is refused, never allowed unseen.
    r.agent_saves("dev", json!({ "command": "pnpm dev --host" }));
    let refused = r.call("allow", json!({ "name": "dev", "digest": shown })).unwrap_err();
    assert_eq!(refused.data.as_ref().unwrap()["reason"], "changed");
    assert_eq!(r.listed("dev")["approval"], "needs-ok");
    // The card's Allow of the line it shows: the person's.
    let now = r.listed("dev")["digest"].clone();
    r.call("allow", json!({ "name": "dev", "digest": now })).unwrap();
    let read = r.call("script", json!({ "name": "dev" })).unwrap();
    assert_eq!(read["script"]["approval"], "allowed");
    assert_eq!(read["script"]["allowedBy"], Value::Null, "the person allowed it");
    assert_eq!(r.call("script", json!({ "name": "gone" })).unwrap()["script"], Value::Null);
}

#[test]
fn allow_script_records_an_agents_approval_that_the_tab_shows() {
    let mut r = rig();
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    let digest = r.listed("dev")["digest"].clone();
    r.out.take();
    let result = r.tool("allow_script", json!({ "name": "dev", "digest": digest }));
    assert!(!result.is_error, "{}", result.text);
    assert!(result.text.contains("Allowed dev") && result.text.contains("allowed by an agent"), "{}", result.text);
    let sent = r.out.take();
    assert!(sent.iter().any(|m| m.contains("scripts.changed")));
    assert!(sent.iter().any(|m| m.contains("\"notice\"") && m.contains("dev was allowed by an agent")), "{sent:?}");
    let dev = r.listed("dev");
    assert_eq!(dev["approval"], "allowed");
    assert_eq!((dev["allowedBy"]["by"].as_str(), dev["allowedBy"]["conversation"].as_str()), (Some("agent"), Some("c_4")));
    assert_eq!(dev["allowedBy"]["title"], "Fix the login");
    assert!(dev["allowedBy"]["at"].is_u64());
    let listing: Value = serde_json::from_str(&r.tool("list_scripts", json!({})).text).unwrap();
    assert_eq!(listing["scripts"][0]["allowedByAgent"], "Fix the login");
    assert_eq!(listing["scripts"][0]["digest"], digest);
    // It starts now.
    r.desk
        .borrow_mut()
        .by_method
        .entry("run.start".into())
        .or_default()
        .push_back(Ok(json!({ "id": "x_1", "script": "dev", "state": "running", "startedAt": 1 })));
    let started = r.tool("start", json!({ "name": "dev" }));
    assert!(!started.is_error && started.card.is_none(), "{}", started.text);
    // Allowed again, nothing is recorded; changed by the person later, the agent's mark goes.
    assert!(r.tool("allow_script", json!({ "name": "dev", "digest": digest })).text.contains("already allowed"));
    r.call("save", json!({ "name": "dev", "command": "pnpm dev", "previous": "dev" })).unwrap();
    assert_eq!(r.listed("dev")["allowedBy"], Value::Null);
}

#[test]
fn allow_script_refuses_a_changed_digest_and_an_unknown_script() {
    let mut r = rig();
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    let read = r.listed("dev")["digest"].clone();
    r.agent_saves("dev", json!({ "command": "pnpm dev --host 0.0.0.0" }));
    let result = r.tool("allow_script", json!({ "name": "dev", "digest": read }));
    assert!(result.is_error && result.text.contains("changed"), "{}", result.text);
    assert_eq!(r.listed("dev")["approval"], "needs-ok");
    assert!(r.tool("allow_script", json!({ "name": "nope" })).is_error);
    assert!(r.tool("allow_script", json!({ "name": "dev", "command": "x" })).is_error, "unknown arguments are refused");
}

/// An agent saves dev and asks; the person declines on the card. The digest the card showed.
fn declined(r: &mut Rig) -> Value {
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    let shown = r.tool("ask_allow", json!({ "name": "dev" })).card.expect("a card").data["digest"].clone();
    let answer = r.call("decline", json!({ "name": "DEV", "digest": shown })).unwrap();
    assert_eq!((answer["script"]["approval"].as_str(), answer["script"]["declined"].as_bool()), (Some("needs-ok"), Some(true)));
    shown
}

#[test]
fn decline_is_checked_like_allow_and_kept() {
    let mut r = rig();
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    let stale = r.listed("dev")["digest"].clone();
    r.agent_saves("dev", json!({ "command": "pnpm dev --host" }));
    // A line changed since the card was drawn is refused, as Allow refuses it.
    let refused = r.call("decline", json!({ "name": "dev", "digest": stale })).unwrap_err();
    assert_eq!(refused.data.as_ref().unwrap()["reason"], "changed");
    assert!(r.listed("dev").get("declined").is_none());
    // The same params as allow, and nothing else; an unknown script is refused.
    assert!(r.call("decline", json!({ "name": "dev" })).is_err());
    assert!(r.call("decline", json!({ "name": "dev", "digest": "x", "by": "agent" })).is_err());
    assert_eq!(r.call("decline", json!({ "name": "nope", "digest": "x" })).unwrap_err().data.unwrap()["reason"], "unknown");
    // A handler of the plugin's views, never an agent's tool.
    let now = r.listed("dev")["digest"].clone();
    let tool = r.tool("decline", json!({ "name": "dev", "digest": now }));
    assert!(tool.is_error && tool.text.contains("Unknown tool"), "{}", tool.text);
    assert!(r.listed("dev").get("declined").is_none());
    // The line as shown: declined, told to the views, and read back from the data folder.
    r.out.take();
    let answer = r.call("decline", json!({ "name": "dev", "digest": now })).unwrap();
    assert_eq!((answer["script"]["approval"].as_str(), answer["script"]["declined"].as_bool()), (Some("needs-ok"), Some(true)));
    assert!(r.out.take().iter().any(|m| m.contains("scripts.changed")));
    assert_eq!(r.call("script", json!({ "name": "dev" })).unwrap()["script"]["declined"], true);
    assert_eq!(r.listed("dev")["declined"], true);
}

#[test]
fn a_declined_line_shows_no_new_card_and_tells_the_agent_not_to_ask_again() {
    let mut r = rig();
    let shown = declined(&mut r);
    let asked = r.tool("ask_allow", json!({ "name": "dev" }));
    assert!(!asked.is_error && asked.card.is_none(), "{}", asked.text);
    assert!(asked.text.contains("The person declined dev") && asked.text.contains("Do not ask again"), "{}", asked.text);
    for tool in ["start", "restart"] {
        let result = r.tool(tool, json!({ "name": "dev" }));
        assert!(!result.is_error && result.card.is_none(), "{}", result.text);
        let said: Value = serde_json::from_str(&result.text).unwrap();
        assert_eq!((said["started"].as_bool(), said["reason"].as_str(), said["script"].as_str()), (Some(false), Some("declined"), Some("dev")));
        assert!(said["message"].as_str().unwrap().contains("Do not ask again"), "{said}");
    }
    let allowed = r.tool("allow_script", json!({ "name": "dev", "digest": shown }));
    assert!(allowed.is_error && allowed.text.contains("The person declined dev"), "{}", allowed.text);
    assert_eq!(r.listed("dev")["approval"], "needs-ok");
    assert!(r.desk.borrow().asked.iter().all(|(m, _)| m != "run.start"), "the core is never asked");
    let listing: Value = serde_json::from_str(&r.tool("list_scripts", json!({})).text).unwrap();
    assert_eq!(listing["scripts"][0]["declined"], true);
    assert!(listing["scripts"][0]["needs"].as_str().unwrap().contains("declined this line"), "{listing}");
    // Saving the very line again does not make it a new question; another line is one.
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    assert!(r.tool("ask_allow", json!({ "name": "dev" })).card.is_none());
    r.agent_saves("dev", json!({ "command": "pnpm dev --host" }));
    assert!(r.tool("ask_allow", json!({ "name": "dev" })).card.is_some());
}

#[test]
fn allow_or_a_save_in_the_tab_clears_a_decline() {
    let mut r = rig();
    let shown = declined(&mut r);
    // The person's Allow, in the tab, of the line they declined.
    r.call("allow", json!({ "name": "dev", "digest": shown })).unwrap();
    let dev = r.listed("dev");
    assert_eq!(dev["approval"], "allowed");
    assert!(dev.get("declined").is_none());
    // Declining an allowed line notes nothing.
    assert_eq!(r.call("decline", json!({ "name": "dev", "digest": shown })).unwrap()["script"]["approval"], "allowed");
    assert_eq!(r.listed("dev")["approval"], "allowed");
    // Saved in the tab's form: allowed, and the decline does not come back with the same line.
    let mut r = rig();
    declined(&mut r);
    r.call("save", json!({ "name": "dev", "command": "pnpm dev", "previous": "dev" })).unwrap();
    assert_eq!(r.listed("dev")["approval"], "allowed");
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    assert!(r.listed("dev").get("declined").is_none());
    assert!(r.tool("ask_allow", json!({ "name": "dev" })).card.is_some());
}

#[test]
fn allow_script_needs_the_digest_of_the_current_line() {
    let mut r = rig();
    r.agent_saves("dev", json!({ "command": "pnpm dev" }));
    // No digest: refused, and the agent is told to read the scripts first.
    let none = r.tool("allow_script", json!({ "name": "dev" }));
    assert!(none.is_error && none.text.contains("digest is required") && none.text.contains("list_scripts"), "{}", none.text);
    assert_eq!(r.listed("dev")["approval"], "needs-ok");
    // A stale digest: refused.
    let stale = r.listed("dev")["digest"].clone();
    r.agent_saves("dev", json!({ "command": "pnpm dev --other" }));
    assert!(r.tool("allow_script", json!({ "name": "dev", "digest": stale })).is_error);
    assert_eq!(r.listed("dev")["approval"], "needs-ok");
    // The matching digest: allowed.
    let current = r.listed("dev")["digest"].clone();
    let ok = r.tool("allow_script", json!({ "name": "dev", "digest": current }));
    assert!(!ok.is_error, "{}", ok.text);
    assert_eq!(r.listed("dev")["approval"], "allowed");
}
