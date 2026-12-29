// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::plugin::{Browser, Core};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The conversation requests the stand-in core got, and what it answers.
type Asked = Rc<RefCell<Vec<(String, Value)>>>;

struct FakeCore(Asked, Result<String, String>);

impl Core for FakeCore {
    fn request(&mut self, method: &str, _params: &str) -> Result<String, String> {
        Err(format!("{method}: not a browser request here"))
    }

    fn settings(&mut self) -> Result<String, String> {
        Err("no host".into())
    }

    fn conversations(&mut self, method: &str, params: &str) -> Result<String, String> {
        self.0.borrow_mut().push((method.into(), serde_json::from_str(params).unwrap()));
        self.1.clone()
    }
}

fn fake(answer: Result<String, String>) -> (Browser, Asked) {
    let asked = Asked::default();
    (Browser::with_core(Box::new(FakeCore(asked.clone(), answer))), asked)
}

#[test]
fn lists_the_open_conversations_newest_first_with_their_id_and_title() {
    let answer = json!({
        "conversations": [
            { "id": "c_2", "title": "Fix layout", "state": "working", "tags": [], "agent": "claude" },
            { "id": "c_old", "title": "Gone", "state": "ended" },
            { "id": "c_1", "state": "your-turn" },
            { "title": "no id", "state": "done" },
        ],
        "total": 4,
        "caps": {}
    });
    let (mut browser, asked) = fake(Ok(answer.to_string()));
    let listed = browser.view_call("page.conversations", &json!({})).unwrap();
    assert_eq!(listed, json!({ "conversations": [{ "id": "c_2", "title": "Fix layout" }, { "id": "c_1", "title": "" }] }));
    let asked = asked.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, "conversation.list");
    let states = asked[0].1["states"].as_array().unwrap();
    assert!(!states.contains(&json!("ended")), "ended conversations are not asked for");
    assert_eq!(states.len(), 4);
}

#[test]
fn a_refusal_of_the_core_comes_back_as_the_calls_error() {
    let (mut browser, _) = fake(Err("conversation.list: plugin browser is not granted the workspace's conversations".into()));
    let error = browser.view_call("page.conversations", &json!({})).unwrap_err();
    assert!(format!("{error:?}").contains("not granted"), "{error:?}");
}

#[test]
fn an_answer_that_is_no_list_gives_an_empty_one() {
    let (mut browser, _) = fake(Ok("{}".into()));
    assert_eq!(browser.view_call("page.conversations", &json!({})).unwrap(), json!({ "conversations": [] }));
}

#[test]
fn it_takes_no_parameter() {
    let (mut browser, asked) = fake(Ok("{}".into()));
    assert!(browser.view_call("page.conversations", &json!({ "limit": 3 })).is_err());
    assert!(asked.borrow().is_empty());
}
