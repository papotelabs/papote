//! What the tests share: a fresh folder, and a stand-in core that records each request and
//! answers from a script of answers.

use crate::core::Core;
use papote_plugin_sdk::ids::new_id;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

/// A new empty folder under the system's temporary folder.
pub fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("papote-runner-{tag}-{}", new_id("t")));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What the stand-in core was asked, and what it answers next.
#[derive(Default)]
pub struct Desk {
    /// Each request: its method and params.
    pub asked: Vec<(String, Value)>,
    /// Answers for the next requests, in order; when none is left, `run.list` answers
    /// `{ runs: [] }` and anything else `{}`.
    pub answers: VecDeque<Result<Value, String>>,
    /// Answers for one method, taken before `answers` while that method has some left.
    pub by_method: std::collections::HashMap<String, VecDeque<Result<Value, String>>>,
}

/// A clock that moves only when slept on.
pub struct FakeClock(pub Rc<std::cell::Cell<std::time::Duration>>);

impl crate::core::Clock for FakeClock {
    fn now(&self) -> std::time::Duration {
        self.0.get()
    }

    fn sleep(&mut self, d: std::time::Duration) {
        self.0.set(self.0.get() + d);
    }
}

/// The stand-in core, sharing its desk with the test.
pub struct FakeCore(pub Rc<RefCell<Desk>>);

impl Core for FakeCore {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        let mut desk = self.0.borrow_mut();
        desk.asked.push((method.to_owned(), serde_json::from_str(params).unwrap()));
        let mine = desk.by_method.get_mut(method).and_then(VecDeque::pop_front);
        let answer = mine.or_else(|| desk.answers.pop_front()).unwrap_or_else(|| Ok(if method == "run.list" { json!({ "runs": [] }) } else { json!({}) }));
        answer.map(|v| v.to_string())
    }
}
