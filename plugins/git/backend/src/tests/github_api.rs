//! GitHub's API as the tests script it (`pull_request_tests.rs`, `pull_request_remote_tests.rs`,
//! `finish_pr_tests.rs`): the [`Api`] host keeps each request and answers it with the next
//! scripted answer, over the [`Github`] host that takes github.com to a bare folder, so no test
//! reaches the network and none holds a token.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::push_tests::{Github, Runs, redirected};
use super::{Rig, TempDir};
use crate::host::{Host, HttpRequest, HttpResponse, Run, RunError, RunOutput};
use crate::plugin::GitPlugin;

pub(super) type Requests = Rc<RefCell<Vec<HttpRequest>>>;
type Answers = Rc<RefCell<VecDeque<Result<HttpResponse, String>>>>;

/// GitHub's API as a test scripts it, over the host that takes github.com to the bare folder.
struct Api {
    inner: Github,
    seen: Requests,
    answers: Answers,
    core: Option<Core>,
}

/// The core's `conversation.*` as a test scripts it: each request kept, answered with the next
/// scripted answer (`{ "items": [] }` when none is left).
#[derive(Default)]
pub(super) struct CoreLog {
    pub asked: Vec<(String, Value)>,
    pub replies: VecDeque<Result<Value, String>>,
}

pub(super) type Core = Rc<RefCell<CoreLog>>;

impl Host for Api {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        self.inner.git(run)
    }
    fn file_size(&self, path: &str) -> Option<u64> {
        self.inner.file_size(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.inner.read(path)
    }
    fn modified(&self, path: &str) -> Option<u64> {
        self.inner.modified(path)
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.write(path, bytes)
    }
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.put(path, bytes)
    }
    fn remove_tree(&self, path: &str) -> Result<(), crate::sweep::Stuck> {
        self.inner.remove_tree(path)
    }
    fn links(&self, path: &str) -> Result<Vec<String>, crate::sweep::Stuck> {
        self.inner.links(path)
    }
    fn remove_links(&self, path: &str, names: &[String]) -> Result<(), crate::sweep::Stuck> {
        self.inner.remove_links(path, names)
    }
    fn event(&mut self, event: &papote_plugin_sdk::events::Event) {
        self.inner.event(event);
    }
    fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.seen.borrow_mut().push(request.clone());
        self.answers.borrow_mut().pop_front().unwrap_or_else(|| Err("no answer scripted".to_owned()))
    }
    fn conversation(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let Some(core) = &self.core else {
            return Err(crate::host::NO_CONVERSATIONS.to_owned());
        };
        let mut core = core.borrow_mut();
        core.asked.push((method.to_owned(), params.clone()));
        core.replies.pop_front().unwrap_or_else(|| Ok(json!({ "items": [] })))
    }
}

pub(super) fn answer(status: u16, body: Value) -> Result<HttpResponse, String> {
    Ok(HttpResponse { status, body: body.to_string().into_bytes() })
}

/// The answer to a pull request opened from `head` at the commit `sha` into `base`.
pub(super) fn opened(number: u64, base: &str, head: &str, draft: bool, sha: &str) -> Result<HttpResponse, String> {
    let url = format!("https://github.com/ada/x/pull/{number}");
    answer(201, json!({ "number": number, "html_url": url, "draft": draft, "base": { "ref": base }, "head": { "ref": head, "sha": sha } }))
}

pub(super) fn rig(lab: &TempDir, strict: bool, answers: Vec<Result<HttpResponse, String>>) -> (Rig, Requests, Runs) {
    let (inner, runs) = redirected(lab, false, strict);
    rig_on(inner, runs, answers)
}

/// [`rig`] over a host the test set up itself.
pub(super) fn rig_on(inner: Github, runs: Runs, answers: Vec<Result<HttpResponse, String>>) -> (Rig, Requests, Runs) {
    rig_core(inner, runs, answers, None)
}

/// [`rig_on`] with a core that answers the plugin's `conversation.*` requests (`core`).
pub(super) fn rig_core(inner: Github, runs: Runs, answers: Vec<Result<HttpResponse, String>>, core: Option<Core>) -> (Rig, Requests, Runs) {
    let seen = Requests::default();
    let host = Api { inner, seen: seen.clone(), answers: Rc::new(RefCell::new(answers.into())), core };
    (Server::new(GitPlugin::new(Box::new(host))), seen, runs)
}
